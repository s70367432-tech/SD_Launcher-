//! Secure installer for the Modrinth .mrpack format.

use crate::download::{download_file, DownloadTask};
use crate::error::{Error, ProgressCallback, Result};
use crate::util::safe_join;
use serde::Deserialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MrpackIndex {
    pub format_version: u32,
    pub game: String,
    pub name: String,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub dependencies: HashMap<String, String>,
    #[serde(default)]
    pub files: Vec<MrpackFile>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MrpackFile {
    pub path: String,
    #[serde(default)]
    pub hashes: HashMap<String, String>,
    #[serde(default)]
    pub downloads: Vec<String>,
    #[serde(default)]
    pub env: Option<MrpackEnvironment>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MrpackEnvironment {
    #[serde(default)]
    pub client: Option<String>,
    #[serde(default)]
    pub server: Option<String>,
}

/// Install a Modrinth .mrpack into an isolated instance directory.
/// Only client-required files are downloaded; optional files are left out.
/// Overrides are copied with path traversal protection.
pub async fn install_mrpack(
    archive_path: &Path,
    instance_dir: &Path,
    progress: Option<ProgressCallback>,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<MrpackIndex> {
    std::fs::create_dir_all(instance_dir)?;
    let file = std::fs::File::open(archive_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut index_text = String::new();
    {
        let mut index_file = archive.by_name("modrinth.index.json")
            .map_err(|_| Error::validation("This file is not a valid Modrinth modpack: missing modrinth.index.json"))?;
        index_file.read_to_string(&mut index_text)?;
    }
    let index: MrpackIndex = serde_json::from_str(&index_text)?;
    if index.format_version != 1 || index.game != "minecraft" {
        return Err(Error::validation("Unsupported Modrinth modpack format or game."));
    }

    for item in &index.files {
        if let Some(env) = &item.env {
            if env.client.as_deref() == Some("unsupported") || env.client.as_deref() == Some("optional") {
                continue;
            }
        }
        let url = item.downloads.first()
            .ok_or_else(|| Error::validation(format!("No download URL for modpack file {}", item.path)))?;
        let destination = safe_join(instance_dir, &item.path)?;
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let task = DownloadTask::new(url.clone(), destination, format!("Modpack: {}", item.path))
            .with_sha1(item.hashes.get("sha1").cloned());
        download_file(&task, progress.clone(), cancel.clone(), true).await?;
    }

    // Apply only client overrides. Server-only overrides are deliberately ignored.
    for i in 0..archive.len() {
        if let Some(flag) = &cancel {
            if flag.load(Ordering::SeqCst) {
                return Err(Error::Cancelled);
            }
        }
        let mut entry = archive.by_index(i)?;
        let raw_name = entry.name().replace('\\', "/");
        let relative = raw_name.strip_prefix("overrides/")
            .or_else(|| raw_name.strip_prefix("client-overrides/"));
        let Some(relative) = relative else { continue };
        if relative.is_empty() || entry.is_dir() { continue; }
        let destination: PathBuf = safe_join(instance_dir, relative)?;
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        std::fs::write(destination, bytes)?;
    }
    Ok(index)
}
