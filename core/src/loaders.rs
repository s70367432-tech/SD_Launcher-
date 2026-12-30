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


/// Install Forge using its official installer and return the generated profile ID.
pub async fn install_forge_client(
    mc_version: &str,
    requested_loader: Option<&str>,
    java: &Path,
    layout: &Layout,
) -> Result<String> {
    let forge_version = if let Some(version) = requested_loader {
        version.to_string()
    } else {
        let value: serde_json::Value = reqwest::Client::new()
            .get("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json")
            .send().await?.error_for_status()?.json().await?;
        let promos = value.get("promos").and_then(|v| v.as_object())
            .ok_or_else(|| Error::other("Forge version metadata is unavailable"))?;
        promos.get(&format!("{mc_version}-recommended"))
            .or_else(|| promos.get(&format!("{mc_version}-latest")))
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .ok_or_else(|| Error::other(format!("Forge has no published build for Minecraft {mc_version}")))?
    };
    let name = format!("{mc_version}-{forge_version}");
    let url = format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{name}/forge-{name}-installer.jar");
    let game_dir = layout.minecraft.to_string_lossy().into_owned();
    let args = ["--installClient", game_dir.as_str()];
    install_java_installer(&url, &format!("forge-{name}-installer.jar"), java, layout, &args).await?;
    Ok(format!("{mc_version}-forge-{forge_version}"))
}

/// Install NeoForge using its official Maven installer and return the generated profile ID.
/// If no loader version is specified, the newest stable build matching the
/// Minecraft minor/patch line is selected from official Maven metadata.
pub async fn install_neoforge_client(
    mc_version: &str,
    requested_loader: Option<&str>,
    java: &Path,
    layout: &Layout,
) -> Result<String> {
    let loader_version = if let Some(version) = requested_loader {
        version.to_string()
    } else {
        let parts: Vec<&str> = mc_version.split('.').collect();
        if parts.len() < 3 || parts[0] != "1" {
            return Err(Error::other(format!("Cannot automatically select NeoForge for Minecraft {mc_version}")));
        }
        let prefix = if mc_version == "1.20.1" { "47.1.".to_string() }
            else { format!("{}.{}.", parts[1], parts[2]) };
        let xml = reqwest::Client::new()
            .get("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml")
            .send().await?.error_for_status()?.text().await?;
        xml.split("<version>").skip(1)
            .filter_map(|v| v.split("</version>").next())
            .filter(|v| v.starts_with(&prefix) && !v.contains("beta") && !v.contains("alpha"))
            .last()
            .map(str::to_string)
            .ok_or_else(|| Error::other(format!("No stable NeoForge build found for Minecraft {mc_version}")))?
    };
    let installer_name = format!("neoforge-{loader_version}-installer.jar");
    let url = format!("https://maven.neoforged.net/releases/net/neoforged/neoforge/{loader_version}/{installer_name}");
    let game_dir = layout.minecraft.to_string_lossy().into_owned();
    let args = ["--installClient", game_dir.as_str()];
    install_java_installer(&url, &installer_name, java, layout, &args).await?;
    Ok(format!("{mc_version}-neoforge-{loader_version}"))
}

async fn install_java_installer(
    url: &str,
    file_name: &str,
    java: &Path,
    layout: &Layout,
    args: &[&str],
) -> Result<()> {
    std::fs::create_dir_all(&layout.cache)?;
    let installer_path = layout.cache.join(file_name);
    if !installer_path.exists() {
        let task = DownloadTask::new(url, installer_path.clone(), format!("Download {file_name}"));
        download_file(&task, None, None, true).await?;
    }
    let output = Command::new(java).arg("-jar").arg(&installer_path).args(args).output()?;
    if !output.status.success() {
        return Err(Error::other(format!("Mod loader installer failed: {}", String::from_utf8_lossy(&output.stderr))));
    }
    Ok(())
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
