//! Resource pack manager (list, import ZIP, enable/disable, remove).

use crate::error::{Error, Result};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct ResourcePackEntry {
    pub file_name: String,
    pub path: PathBuf,
    pub enabled: bool,
    pub size_bytes: u64,
}

pub fn list_packs(dir: &Path) -> Result<Vec<ResourcePackEntry>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let enabled = if name.ends_with(".zip") {
            true
        } else if name.ends_with(".zip.disabled") {
            false
        } else {
            continue;
        };
        let size_bytes = entry.metadata()?.len();
        out.push(ResourcePackEntry {
            file_name: name,
            path,
            enabled,
            size_bytes,
        });
    }
    out.sort_by(|a, b| a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase()));
    Ok(out)
}

/// Import a ZIP resource pack after verifying it is a valid ZIP archive.
pub fn import_pack(source_zip: &Path, dir: &Path) -> Result<PathBuf> {
    let ext = source_zip
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext != "zip" {
        return Err(Error::validation("Resource packs must be .zip files."));
    }
    // Validate ZIP structure to reject corrupted files early.
    let file = std::fs::File::open(source_zip)?;
    let _archive = zip::ZipArchive::new(file)
        .map_err(|e| Error::Archive(format!("Invalid resource pack ZIP: {e}")))?;

    std::fs::create_dir_all(dir)?;
    let name = source_zip
        .file_name()
        .ok_or_else(|| Error::validation("Missing file name"))?;
    let dest = dir.join(name);
    std::fs::copy(source_zip, &dest)?;
    Ok(dest)
}

pub fn set_enabled(path: &Path, enable: bool) -> Result<PathBuf> {
    crate::mods::set_enabled(path, enable)
}

pub fn remove_pack(path: &Path) -> Result<()> {
    crate::mods::remove_mod(path)
}
