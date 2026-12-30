//! Shader pack manager (list, import ZIP, enable/disable, remove, Iris check).

use crate::error::{Error, Result};
use crate::mods::ModEntry;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct ShaderEntry {
    pub file_name: String,
    pub path: PathBuf,
    pub enabled: bool,
    pub size_bytes: u64,
}

pub fn list_shaders(dir: &Path) -> Result<Vec<ShaderEntry>> {
    let packs = crate::resourcepacks::list_packs(dir)?;
    Ok(packs
        .into_iter()
        .map(|p| ShaderEntry {
            file_name: p.file_name,
            path: p.path,
            enabled: p.enabled,
            size_bytes: p.size_bytes,
        })
        .collect())
}

/// Import a shader pack ZIP after verifying it is a valid ZIP archive.
pub fn import_shader(source_zip: &Path, dir: &Path) -> Result<PathBuf> {
    let ext = source_zip
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext != "zip" {
        return Err(Error::validation("Shader packs must be .zip files."));
    }
    let file = std::fs::File::open(source_zip)?;
    let _archive = zip::ZipArchive::new(file)
        .map_err(|e| Error::Archive(format!("Invalid shader ZIP: {e}")))?;

    std::fs::create_dir_all(dir)?;
    let name = source_zip
        .file_name()
        .ok_or_else(|| Error::validation("Missing file name"))?;
    let dest = dir.join(name);
    std::fs::copy(source_zip, &dest)?;
    Ok(dest)
}

/// Returns true if an Iris-compatible shader loader mod appears installed.
pub fn has_iris_mod(mods: &[ModEntry]) -> bool {
    mods.iter().any(|m| {
        let lower = m.file_name.to_lowercase();
        m.enabled && (lower.contains("iris") || lower.contains("oculus") || lower.contains("optifine"))
    })
}

pub fn set_enabled(path: &Path, enable: bool) -> Result<PathBuf> {
    crate::mods::set_enabled(path, enable)
}

pub fn remove_shader(path: &Path) -> Result<()> {
    crate::mods::remove_mod(path)
}
