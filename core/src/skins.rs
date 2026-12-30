//! Skin manager (saved PNG skins, classic/slim variants, import/export).

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkinModel {
    Classic,
    Slim,
}

impl SkinModel {
    pub fn as_api_str(self) -> &'static str {
        match self {
            SkinModel::Classic => "classic",
            SkinModel::Slim => "slim",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedSkin {
    pub id: String,
    pub name: String,
    pub model: SkinModel,
    pub file_path: PathBuf,
}

/// Validate a PNG skin file header and copy it into `skins_dir`.
pub fn import_skin(source_png: &Path, skins_dir: &Path, name: &str, model: SkinModel) -> Result<SavedSkin> {
    let bytes = std::fs::read(source_png)?;
    // PNG magic bytes.
    if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err(Error::validation("Skin file must be a valid PNG image."));
    }
    std::fs::create_dir_all(skins_dir)?;
    let id = uuid::Uuid::new_v4().to_string();
    let dest = skins_dir.join(format!("{id}.png"));
    std::fs::write(&dest, bytes)?;
    Ok(SavedSkin {
        id,
        name: name.trim().to_string(),
        model,
        file_path: dest,
    })
}

/// Export a saved skin PNG to a user-chosen destination path.
pub fn export_skin(skin: &SavedSkin, dest: &Path) -> Result<()> {
    if !skin.file_path.exists() {
        return Err(Error::MissingFile(skin.file_path.clone()));
    }
    std::fs::copy(&skin.file_path, dest)?;
    Ok(())
}
