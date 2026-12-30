//! Mod loader metadata and version lookup (Vanilla, Fabric, Quilt, Forge, NeoForge).

use crate::error::{Error, Result};
use crate::paths::Layout;
use crate::profiles::ModLoader;
use crate::download::{download_file, DownloadTask};
use std::path::Path;
use std::process::Command;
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


#[derive(Clone, Debug, Deserialize)]
struct FabricInstallerMeta {
    url: String,
    version: String,
    #[serde(default)]
    stable: bool,
}

/// Install Fabric into the launcher's shared Minecraft directory using the
/// official headless Fabric installer. Returns the generated version ID.
pub async fn install_fabric_client(
    mc_version: &str,
    requested_loader: Option<&str>,
    java: &Path,
    layout: &Layout,
) -> Result<String> {
    let loaders = fetch_fabric_versions(mc_version).await?;
    let loader = requested_loader.map(str::to_string).or_else(|| {
        loaders.iter().find(|v| v.loader.stable).or_else(|| loaders.first())
            .map(|v| v.loader.version.clone())
    }).ok_or_else(|| Error::other(format!("No Fabric loader is available for Minecraft {mc_version}")))?;

    let installers: Vec<FabricInstallerMeta> = reqwest::Client::new()
        .get("https://meta.fabricmc.net/v2/versions/installer")
        .send().await?.error_for_status()?.json().await?;
    let installer = installers.iter().find(|v| v.stable).or_else(|| installers.first())
        .ok_or_else(|| Error::other("No Fabric installer is currently available"))?;
    std::fs::create_dir_all(&layout.cache)?;
    let installer_path = layout.cache.join(format!("fabric-installer-{}.jar", installer.version));
    if !installer_path.exists() {
        let task = DownloadTask::new(installer.url.clone(), &installer_path, "Fabric installer");
        download_file(&task, None, None, true).await?;
    }

    let output = Command::new(java)
        .arg("-jar").arg(&installer_path)
        .arg("client")
        .arg("-dir").arg(&layout.minecraft)
        .arg("-mcversion").arg(mc_version)
        .arg("-loader").arg(&loader)
        .arg("-noprofile")
        .output()?;
    if !output.status.success() {
        return Err(Error::other(format!("Fabric installer failed: {}", String::from_utf8_lossy(&output.stderr))));
    }
    Ok(format!("fabric-loader-{loader}-{mc_version}"))
}

/// Install Quilt using the official universal CLI installer. Returns its
/// generated version ID.
pub async fn install_quilt_client(
    mc_version: &str,
    requested_loader: Option<&str>,
    java: &Path,
    layout: &Layout,
) -> Result<String> {
    let loaders = fetch_quilt_versions(mc_version).await?;
    let loader = requested_loader.map(str::to_string).or_else(|| {
        loaders.iter().find(|v| v.loader.stable).or_else(|| loaders.first())
            .map(|v| v.loader.version.clone())
    }).ok_or_else(|| Error::other(format!("No Quilt loader is available for Minecraft {mc_version}")))?;

    std::fs::create_dir_all(&layout.cache)?;
    let installer_path = layout.cache.join("quilt-installer-latest.jar");
    if !installer_path.exists() {
        let task = DownloadTask::new(
            "https://quiltmc.org/api/v1/download-latest-installer/java-universal",
            &installer_path,
            "Quilt installer",
        );
        download_file(&task, None, None, true).await?;
    }
    let install_dir = format!("--install-dir=\"{}\"", layout.minecraft.display());
    let output = Command::new(java)
        .arg("-jar").arg(&installer_path)
        .arg("install").arg("client")
        .arg(mc_version).arg(&loader)
        .arg(install_dir)
        .arg("--no-profile")
        .output()?;
    if !output.status.success() {
        return Err(Error::other(format!("Quilt installer failed: {}", String::from_utf8_lossy(&output.stderr))));
    }
    Ok(format!("quilt-loader-{loader}-{mc_version}"))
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
