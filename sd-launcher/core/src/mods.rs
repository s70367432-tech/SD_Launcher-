//! Per-installation mod manager (list, enable/disable, import JAR, remove).

use crate::error::{Error, Result};
use std::path::{Path, PathBuf};

/// An installed mod file inside an installation's `mods/` directory.
#[derive(Clone, Debug)]
pub struct ModEntry {
    pub file_name: String,
    pub path: PathBuf,
    pub enabled: bool,
    pub size_bytes: u64,
}

/// List all `.jar` and `.jar.disabled` mods in `mods_dir`.
pub fn list_mods(mods_dir: &Path) -> Result<Vec<ModEntry>> {
    if !mods_dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(mods_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let enabled = if name.ends_with(".jar") {
            true
        } else if name.ends_with(".jar.disabled") {
            false
        } else {
            continue;
        };
        let size_bytes = entry.metadata()?.len();
        out.push(ModEntry {
            file_name: name,
            path,
            enabled,
            size_bytes,
        });
    }
    out.sort_by(|a, b| a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase()));
    Ok(out)
}

/// Toggle a mod between `.jar` and `.jar.disabled`.
pub fn set_enabled(path: &Path, enable: bool) -> Result<PathBuf> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| Error::validation("Invalid mod path"))?;
    let new_name = if enable {
        name.strip_suffix(".disabled").unwrap_or(&name).to_string()
    } else if name.ends_with(".disabled") {
        name
    } else {
        format!("{name}.disabled")
    };
    let dest = path.with_file_name(new_name);
    if dest != path {
        std::fs::rename(path, &dest)?;
    }
    Ok(dest)
}

/// Import a local `.jar` file into `mods_dir`.
pub fn import_mod(source_jar: &Path, mods_dir: &Path) -> Result<PathBuf> {
    let ext = source_jar
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext != "jar" {
        return Err(Error::validation("Only .jar files can be imported as mods."));
    }
    std::fs::create_dir_all(mods_dir)?;
    let name = source_jar
        .file_name()
        .ok_or_else(|| Error::validation("Missing file name"))?;
    let dest = mods_dir.join(name);
    std::fs::copy(source_jar, &dest)?;
    Ok(dest)
}

/// Remove a mod file.
pub fn remove_mod(path: &Path) -> Result<()> {
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    Ok(())
}
