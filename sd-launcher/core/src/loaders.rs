//! Mod loader metadata and version lookup (Vanilla, Fabric, Quilt, Forge, NeoForge).

use crate::error::Result;
use crate::profiles::ModLoader;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct FabricLoaderVersion {
    pub loader: FabricLoaderMeta,
}

#[derive(Clone, Debug, Deserialize)]
pub struct FabricLoaderMeta {
    pub version: String,
    #[serde(default)]
    pub stable: bool,
}

/// Fetch available Fabric loader versions for a Minecraft version.
pub async fn fetch_fabric_versions(mc_version: &str) -> Result<Vec<FabricLoaderVersion>> {
    let url = format!("https://meta.fabricmc.net/v2/versions/loader/{mc_version}");
    let resp = reqwest::Client::new().get(&url).send().await?.error_for_status()?;
    Ok(resp.json::<Vec<FabricLoaderVersion>>().await?)
}

/// Fetch available Quilt loader versions for a Minecraft version.
pub async fn fetch_quilt_versions(mc_version: &str) -> Result<Vec<FabricLoaderVersion>> {
    let url = format!("https://meta.quiltmc.org/v3/versions/loader/{mc_version}");
    let resp = reqwest::Client::new().get(&url).send().await?.error_for_status()?;
    Ok(resp.json::<Vec<FabricLoaderVersion>>().await?)
}

/// Short human-readable description of a mod loader.
pub fn loader_description(loader: ModLoader) -> &'static str {
    match loader {
        ModLoader::Vanilla => "Unmodified official Minecraft Java Edition.",
        ModLoader::Fabric => "Lightweight, fast modding toolchain ideal for Sodium, Iris & modern mods.",
        ModLoader::Quilt => "Community-driven fork of Fabric with extended APIs.",
        ModLoader::Forge => "Long-standing mod loader with a huge ecosystem of classic and modern mods.",
        ModLoader::NeoForge => "Modern fork of Forge focused on active Minecraft releases.",
    }
}
