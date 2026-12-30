//! Java runtime detection, compatibility checks and management.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

/// A discovered or user-registered Java runtime.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JavaRuntime {
    pub id: String,
    pub name: String,
    pub executable: PathBuf,
    pub major: u32,
    pub vendor: String,
    pub arch: String,
    pub source: String,
}

impl JavaRuntime {
    /// Returns true if this runtime satisfies `required_major`.
    pub fn is_compatible(&self, required_major: u32) -> bool {
        self.major >= required_major
    }
}

/// Detect Java runtimes installed on the system (PATH, JAVA_HOME, common dirs).
pub fn detect_java_runtimes() -> Vec<JavaRuntime> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    let exe_name = if cfg!(windows) { "java.exe" } else { "java" };

    if let Ok(java_home) = std::env::var("JAVA_HOME") {
        candidates.push(PathBuf::from(java_home).join("bin").join(exe_name));
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            candidates.push(dir.join(exe_name));
        }
    }

    #[cfg(windows)]
    {
        for base in [
            r"C:\Program Files\Java",
            r"C:\Program Files\Eclipse Adoptium",
            r"C:\Program Files\AdoptOpenJDK",
            r"C:\Program Files\Microsoft",
        ] {
            if let Ok(entries) = std::fs::read_dir(base) {
                for e in entries.flatten() {
                    candidates.push(e.path().join("bin").join("java.exe"));
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        for base in ["/usr/lib/jvm", "/usr/java", "/opt/java"] {
            if let Ok(entries) = std::fs::read_dir(base) {
                for e in entries.flatten() {
                    candidates.push(e.path().join("bin").join("java"));
                }
            }
        }
    }

    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for path in candidates {
        if !path.is_file() {
            continue;
        }
        let key = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if !seen.insert(key) {
            continue;
        }
        if let Ok(rt) = probe_java(&path) {
            found.push(rt);
        }
    }
    found.sort_by(|a, b| b.major.cmp(&a.major));
    found
}

/// Probe a Java executable by running `java -version`.
pub fn probe_java(executable: &Path) -> Result<JavaRuntime> {
    if !executable.is_file() {
        return Err(Error::JavaNotFound(executable.display().to_string()));
    }
    let out = Command::new(executable)
        .arg("-version")
        .output()
        .map_err(|e| Error::JavaNotFound(e.to_string()))?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    let major = parse_java_major(&text).unwrap_or(0);
    let vendor = if text.contains("Temurin") || text.contains("Adoptium") {
        "Eclipse Adoptium"
    } else if text.contains("OpenJDK") {
        "OpenJDK"
    } else if text.contains("GraalVM") {
        "GraalVM"
    } else {
        "Unknown"
    }
    .to_string();
    let arch = if text.contains("64-Bit") || text.contains("x86_64") || text.contains("amd64") {
        "x86_64"
    } else if text.contains("aarch64") || text.contains("arm64") {
        "aarch64"
    } else {
        std::env::consts::ARCH
    }
    .to_string();

    Ok(JavaRuntime {
        id: format!("java-{major}-{}", executable.to_string_lossy()),
        name: format!("Java {major} ({vendor})"),
        executable: executable.to_path_buf(),
        major,
        vendor,
        arch,
        source: "detected".into(),
    })
}

/// Parse the major Java version from `java -version` output.
pub fn parse_java_major(output: &str) -> Option<u32> {
    let quoted = output.split('"').nth(1)?;
    let mut parts = quoted.split('.');
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(first)
    }
}

/// Pick the best detected Java runtime for a required major version.
pub fn select_best_runtime(runtimes: &[JavaRuntime], required_major: u32) -> Option<JavaRuntime> {
    runtimes
        .iter()
        .filter(|r| r.major >= required_major)
        .min_by_key(|r| r.major - required_major)
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_modern_and_legacy_versions() {
        assert_eq!(parse_java_major("openjdk version \"21.0.2\" 2024-01-16"), Some(21));
        assert_eq!(parse_java_major("java version \"1.8.0_402\""), Some(8));
        assert_eq!(parse_java_major("openjdk version \"17.0.10\""), Some(17));
    }
}
