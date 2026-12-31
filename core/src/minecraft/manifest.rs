//! Minecraft version manifest (the list of all released versions).

use crate::error::{Error, Result};
use serde::Deserialize;

/// Mojang's version manifest endpoint (v2).
pub const MANIFEST_URL: &str = "https://launchermeta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Deserialize, Clone, Debug)]
pub struct VersionManifest {
    pub latest: Latest,
    pub versions: Vec<VersionRef>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Latest {
    pub release: String,
    pub snapshot: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct VersionRef {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default)]
    pub release_time: Option<String>,
    #[serde(default)]
    pub sha1: Option<String>,
}

impl VersionRef {
    pub fn is_release(&self) -> bool {
        self.kind == "release"
    }
    pub fn is_snapshot(&self) -> bool {
        self.kind == "snapshot"
    }
}

/// Fetch the live version manifest.
pub async fn fetch_manifest() -> Result<VersionManifest> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(25))
        .build()?;
    let txt = client.get(MANIFEST_URL).send().await?
        .error_for_status()?
        .text().await?;
    Ok(serde_json::from_str(&txt)?)
}

/// Fetch a single version's metadata document by URL.
pub async fn fetch_version_json(url: &str) -> Result<VersionInfo> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(25))
        .build()?;
    let txt = client.get(url).send().await?
        .error_for_status()?
        .text().await?;
    Ok(serde_json::from_str(&txt)?)
}

/// The resolved, parsed version metadata for a single game version.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub inherits_from: Option<String>,
    #[serde(default)]
    pub main_class: Option<String>,
    #[serde(default)]
    pub minecraft_arguments: Option<String>,
    #[serde(default)]
    pub arguments: Option<Arguments>,
    #[serde(default)]
    pub libraries: Vec<crate::minecraft::libraries::Library>,
    #[serde(default)]
    pub asset_index: Option<AssetIndexRef>,
    #[serde(default)]
    pub assets: Option<String>,
    #[serde(default)]
    pub downloads: Downloads,
    #[serde(default)]
    pub java_version: Option<JavaVersionReq>,
    #[serde(default)]
    pub minimum_launcher_version: Option<u32>,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Downloads {
    #[serde(default)]
    pub client: Option<ClientDownload>,
    #[serde(default)]
    pub client_mappings: Option<ClientDownload>,
    #[serde(default)]
    pub server: Option<ClientDownload>,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct ClientDownload {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct AssetIndexRef {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersionReq {
    /// Minimum major Java version required (e.g. 17, 21).
    pub major_version: u32,
}

/// The `arguments` block of a version JSON.
#[derive(Deserialize, Clone, Debug, Default)]
pub struct Arguments {
    #[serde(default)]
    pub jvm: Vec<serde_json::Value>,
    #[serde(default)]
    pub game: Vec<serde_json::Value>,
}

impl VersionInfo {
    /// The client jar download metadata, if present.
    pub fn client_download(&self) -> Option<&ClientDownload> {
        self.downloads.client.as_ref()
    }

    /// The asset index id (e.g. `17`, `1.20`, or `legacy`).
    pub fn asset_index_id(&self) -> Option<&str> {
        self.asset_index.as_ref().map(|a| a.id.as_str()).or(self.assets.as_deref())
    }

    /// Resolve the main class, falling back to the vanilla default.
    pub fn main_class(&self) -> &str {
        self.main_class
            .as_deref()
            .unwrap_or("net.minecraft.client.main.Main")
    }

    /// Required Java major version, defaulting to 8 for legacy versions.
    pub fn required_java_major(&self) -> u32 {
        self.java_version.as_ref().map(|j| j.major_version).unwrap_or(8)
    }
}

/// Parse a version JSON document from a string (used by tests and offline imports).
pub fn parse_version_json(text: &str) -> Result<VersionInfo> {
    serde_json::from_str(text).map_err(Error::from)
}

/// Merge a parent (`inheritsFrom`) version into a child, following Mojang rules:
/// child libraries/arguments are appended, child overrides id/mainClass/etc.
pub fn merge_inherits(child: &mut VersionInfo, parent: &VersionInfo) {
    // Append parent libraries after child libraries.
    let mut libs = child.libraries.clone();
    libs.extend(parent.libraries.clone());
    child.libraries = libs;
    // Merge arguments: parent first, then child appended (child wins on conflict by order).
    if let (Some(c), Some(p)) = (&mut child.arguments, &parent.arguments) {
        let mut jvm = p.jvm.clone();
        jvm.extend(c.jvm.clone());
        let mut game = p.game.clone();
        game.extend(c.game.clone());
        c.jvm = jvm;
        c.game = game;
    } else if child.arguments.is_none() && parent.arguments.is_some() {
        child.arguments = parent.arguments.clone();
    }
    if child.main_class.is_none() {
        child.main_class = parent.main_class.clone();
    }
    if child.asset_index.is_none() && parent.asset_index.is_some() {
        child.asset_index = parent.asset_index.clone();
    }
    if child.assets.is_none() && parent.assets.is_some() {
        child.assets = parent.assets.clone();
    }
    if child.downloads.client.is_none() && parent.downloads.client.is_some() {
        child.downloads.client = parent.downloads.client.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_release_1_20_json() {
        let json = r#"{
            "id":"1.20.4",
            "type":"release",
            "mainClass":"net.minecraft.client.main.Main",
            "assets":"1.20.4",
            "javaVersion":{"majorVersion":17},
            "downloads":{"client":{"url":"https://example/client.jar","sha1":"abc","size":100}},
            "arguments":{"jvm":["-Xmx2G",{"rules":[{"action":"allow","os":{"name":"windows"}}],"value":"-Xss1M"}],"game":["--username","${auth_player_name}"]},
            "libraries":[{"name":"com.mojang:patchy:1.1","url":"https://libraries/"}]
        }"#;
        let v = parse_version_json(json).unwrap();
        assert_eq!(v.id, "1.20.4");
        assert_eq!(v.required_java_major(), 17);
        assert_eq!(v.libraries.len(), 1);
        assert!(v.client_download().is_some());
        assert_eq!(v.arguments.as_ref().unwrap().jvm.len(), 2);
    }

    #[tokio::test]
    async fn live_manifest_fetch_and_parse() {
        // Real network call (sandbox has connectivity to Mojang).
        let m = fetch_manifest().await.expect("fetch manifest");
        assert!(!m.versions.is_empty());
        assert!(!m.latest.release.is_empty());
        // Fetch a concrete version json.
        let rel = m
            .versions
            .iter()
            .find(|v| v.id == m.latest.release)
            .unwrap();
        let v = fetch_version_json(&rel.url).await.expect("fetch version json");
        assert_eq!(v.id, m.latest.release);
    }
}
