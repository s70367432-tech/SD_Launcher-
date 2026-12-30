//! Minecraft asset index handling.

use crate::error::Result;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;

/// Base URL for the Minecraft resource objects CDN.
pub const RESOURCES_BASE: &str = "https://resources.download.minecraft.net";

/// A parsed asset index (`assets/indexes/<id>.json`).
#[derive(Deserialize, Clone, Debug, Default)]
pub struct AssetIndex {
    #[serde(default)]
    pub objects: HashMap<String, AssetObject>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct AssetObject {
    pub hash: String,
    pub size: u64,
}

/// Fetch and parse an asset index document.
pub async fn fetch_asset_index(url: &str) -> Result<AssetIndex> {
    let txt = reqwest::Client::new().get(url).send().await?.text().await?;
    Ok(serde_json::from_str(&txt)?)
}

/// Local path of an asset object: `assets/objects/<hh>/<hash>`.
pub fn asset_object_path(assets_dir: &std::path::Path, hash: &str) -> PathBuf {
    let prefix = &hash[..2.min(hash.len())];
    assets_dir.join("objects").join(prefix).join(hash)
}

/// Download URL of an asset object.
pub fn asset_object_url(hash: &str) -> String {
    let prefix = &hash[..2.min(hash.len())];
    format!("{RESOURCES_BASE}/{prefix}/{hash}")
}
