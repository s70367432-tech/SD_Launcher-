//! Async download manager with progress reporting, integrity verification,
//! cancellation, resumable transfers and *safe* ZIP extraction.

use crate::error::{Error, Progress, ProgressCallback, ProgressPhase, Result};
use crate::util::{safe_join, sha1_bytes, sha1_file, digest_matches};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A single download to perform.
#[derive(Clone, Debug)]
pub struct DownloadTask {
    pub id: String,
    pub url: String,
    pub dest: PathBuf,
    /// Expected SHA-1 (hex). Empty/None disables verification.
    pub expected_sha1: Option<String>,
    /// Human label shown in the UI / console.
    pub label: String,
}

impl DownloadTask {
    pub fn new(url: impl Into<String>, dest: impl Into<PathBuf>, label: impl Into<String>) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            url: url.into(),
            dest: dest.into(),
            expected_sha1: None,
            label: label.into(),
        }
    }
    pub fn with_sha1(mut self, sha1: Option<String>) -> Self {
        self.expected_sha1 = sha1;
        self
    }
}

fn report(
    task: &DownloadTask,
    cb: &Option<ProgressCallback>,
    phase: ProgressPhase,
    downloaded: u64,
    total: Option<u64>,
    bytes_per_sec: f64,
) {
    if let Some(cb) = cb {
        let fraction = total.map(|t| downloaded as f32 / t.max(1) as f32);
        cb(&Progress {
            id: task.id.clone(),
            label: task.label.clone(),
            bytes_downloaded: downloaded,
            bytes_total: total,
            bytes_per_sec,
            phase,
            fraction,
        });
    }
}

/// Download one file. If `resumable` and a partial file exists, resumes via HTTP Range.
pub async fn download_file(
    task: &DownloadTask,
    progress: Option<ProgressCallback>,
    cancel: Option<Arc<AtomicBool>>,
    resumable: bool,
) -> Result<u64> {
    use futures_util::StreamExt;

    if let Some(c) = &cancel {
        if c.load(Ordering::SeqCst) {
            return Err(Error::Cancelled);
        }
    }

    let client = reqwest::Client::new();
    let part_path = if resumable {
        Some(task.dest.with_extension("part"))
    } else {
        None
    };

    let (existing, write_mode) = match &part_path {
        Some(p) if resumable && p.exists() => (std::fs::metadata(p)?.len(), std::fs::OpenOptions::new().append(true).open(p)?),
        _ => (0, {
            let tmp = part_path.clone().unwrap_or_else(|| task.dest.clone());
            std::fs::File::create(&tmp)?
        }),
    };

    report(task, &progress, ProgressPhase::Connecting, existing, None, 0.0);

    let mut req = client.get(&task.url);
    if existing > 0 {
        req = req.header("Range", format!("bytes={existing}-"));
    }
    let resp = req.send().await?;
    let status = resp.status();
    if !status.is_success() && status != reqwest::StatusCode::PARTIAL_CONTENT {
        return Err(Error::Download(format!("HTTP {} for {}", status, task.url)));
    }

    let total_header = resp.content_length();
    // If server ignored the Range request we must restart from scratch.
    let (mut file, mut downloaded) = if status == reqwest::StatusCode::PARTIAL_CONTENT {
        (write_mode, existing)
    } else {
        let tmp = part_path.clone().unwrap_or_else(|| task.dest.clone());
        (std::fs::File::create(&tmp)?, 0u64)
    };

    let total = match total_header {
        Some(t) if existing > 0 => Some(existing + t),
        Some(t) => Some(t),
        None => None,
    };

    let start = Instant::now();
    let mut last_report = Instant::now();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        if let Some(c) = &cancel {
            if c.load(Ordering::SeqCst) {
                return Err(Error::Cancelled);
            }
        }
        let chunk = chunk.map_err(|e| Error::Download(e.to_string()))?;
        use std::io::Write;
        file.write_all(&chunk)?;
        downloaded += chunk.len() as u64;
        let now = Instant::now();
        let elapsed = start.elapsed().as_secs_f64();
        let bps = if elapsed > 0.0 { downloaded as f64 / elapsed } else { 0.0 };
        // Throttle progress callbacks to ~4/sec (but always emit the final one).
        if now.duration_since(last_report) >= Duration::from_millis(250) || total.is_none() {
            last_report = now;
            report(task, &progress, ProgressPhase::Downloading, downloaded, total, bps);
        }
    }
    drop(file);

    let final_path = part_path.clone().unwrap_or_else(|| task.dest.clone());
    if let Some(p) = &part_path {
        if p.exists() {
            std::fs::rename(p, &task.dest)?;
        }
    }
    let _ = final_path;

    // Integrity check.
    report(task, &progress, ProgressPhase::Verifying, downloaded, total, 0.0);
    if let Some(expected) = &task.expected_sha1 {
        let actual = sha1_file(&task.dest)?;
        if !digest_matches(&Some(expected.clone()), &actual) {
            let _ = std::fs::remove_file(&task.dest);
            return Err(Error::Integrity {
                file: task.dest.display().to_string(),
                expected: expected.clone(),
                actual,
            });
        }
    }

    report(task, &progress, ProgressPhase::Done, downloaded, total, 0.0);
    Ok(downloaded)
}

/// Verify an existing file's SHA-1 against an expected value.
pub fn verify_file(path: &Path, expected_sha1: Option<&str>) -> Result<bool> {
    match expected_sha1 {
        None => Ok(true),
        Some(e) if e.is_empty() => Ok(true),
        Some(e) => {
            let actual = sha1_file(path)?;
            Ok(digest_matches(&Some(e.to_string()), &actual))
        }
    }
}

/// Compute SHA-1 of a byte slice (used by tests).
pub fn sha1_of(bytes: &[u8]) -> String {
    sha1_bytes(bytes)
}

/// Extract a ZIP archive into `dest`, rejecting entries that escape `dest`
/// (path traversal / "zip-slip") and excluding listed prefixes (e.g. `META-INF/`).
pub fn extract_zip(
    archive: &Path,
    dest: &Path,
    exclude: &[&str],
    cancel: Option<Arc<AtomicBool>>,
) -> Result<u64> {
    std::fs::create_dir_all(dest)?;
    let file = std::fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let mut extracted = 0u64;
    for i in 0..zip.len() {
        if let Some(c) = &cancel {
            if c.load(Ordering::SeqCst) {
                return Err(Error::Cancelled);
            }
        }
        let mut entry = zip.by_index(i)?;
        let name = entry.name().to_string();
        if exclude.iter().any(|e| name.starts_with(e)) {
            continue;
        }
        let out_path = safe_join(dest, &name).map_err(|_| Error::UnsafeZipEntry(name.clone()))?;
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path)?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        use std::io::Read;
        let mut buf = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut buf)?;
        std::fs::write(&out_path, &buf)?;
        extracted += entry.size();
    }
    Ok(extracted)
}

/// A trivial progress callback that prints to stdout at 1 Hz (used by the CLI).
pub fn stdout_progress() -> ProgressCallback {
    use std::sync::Mutex;
    let last: Arc<Mutex<std::time::Instant>> = Arc::new(Mutex::new(std::time::Instant::now()));
    Arc::new(move |p: &Progress| {
        let now = std::time::Instant::now();
        let mut g = last.lock().unwrap();
        if now.duration_since(*g).as_millis() >= 250 {
            *g = now;
            match p.phase {
                ProgressPhase::Done => eprintln!("[ok]   {} ({} bytes)", p.label, p.bytes_downloaded),
                ProgressPhase::Failed => eprintln!("[fail] {}", p.label),
                ProgressPhase::Cancelled => eprintln!("[cancel] {}", p.label),
                _ => {
                    let pct = p.percent().map(|p| format!("{p}%")).unwrap_or_else(|| "?".into());
                    eprintln!(
                        "[{}] {} {} @ {:.0} B/s",
                        pct, p.label, crate::util::human_bytes(p.bytes_downloaded), p.bytes_per_sec
                    );
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_known_vector() {
        // SHA-1("abc") = a9993e364706816aba3e25717850c26c9cd0d89d
        assert_eq!(
            sha1_of(b"abc"),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
    }

    #[test]
    fn safe_extraction_rejects_traversal() {
        use std::io::Write;
        let dir = std::env::temp_dir().join("sd_zip_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("evil.zip");
        let mut f = std::fs::File::create(&zip_path).unwrap();
        {
            let mut z = zip::ZipWriter::new(&mut f);
            let opts: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default();
            z.start_file("good.txt", opts).unwrap();
            z.write_all(b"hi").unwrap();
            z.start_file("../escape.txt", opts).unwrap();
            z.write_all(b"bad").unwrap();
            z.finish().unwrap();
        }
        drop(f);
        let dest = dir.join("out");
        let res = extract_zip(&zip_path, &dest, &[], None);
        assert!(res.is_err(), "zip-slip must be rejected");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn safe_extraction_allows_normal() {
        use std::io::Write;
        let dir = std::env::temp_dir().join("sd_zip_test2");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("good.zip");
        let mut f = std::fs::File::create(&zip_path).unwrap();
        {
            let mut z = zip::ZipWriter::new(&mut f);
            let opts: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default();
            z.start_file("folder/a.txt", opts).unwrap();
            z.write_all(b"hello").unwrap();
            z.finish().unwrap();
        }
        drop(f);
        let dest = dir.join("out");
        extract_zip(&zip_path, &dest, &[], None).unwrap();
        assert!(dest.join("folder").join("a.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
