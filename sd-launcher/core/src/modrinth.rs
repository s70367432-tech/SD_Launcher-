//! Official Modrinth API v2 client (`https://api.modrinth.com/v2/`).

use crate::error::Result;
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};

pub const API_BASE: &str = "https://api.modrinth.com/v2";

/// Content categories supported by the Modrinth browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectType {
    Mod,
    Modpack,
    ResourcePack,
    Shader,
}

impl ProjectType {
    pub fn as_api_str(self) -> &'static str {
        match self {
            ProjectType::Mod => "mod",
            ProjectType::Modpack => "modpack",
            ProjectType::ResourcePack => "resourcepack",
            ProjectType::Shader => "shader",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct SearchResponse {
    pub hits: Vec<SearchHit>,
    pub offset: u32,
    pub limit: u32,
    pub total_hits: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SearchHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub versions: Vec<String>,
    #[serde(default)]
    pub project_type: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ProjectVersion {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub files: Vec<VersionFile>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct VersionFile {
    pub url: String,
    pub filename: String,
    pub size: u64,
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub hashes: FileHashes,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct FileHashes {
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub sha512: Option<String>,
}

/// Lightweight HTTP client for the Modrinth v2 API.
#[derive(Clone)]
pub struct ModrinthClient {
    http: reqwest::Client,
}

impl Default for ModrinthClient {
    fn default() -> Self {
        Self::new()
    }
}

impl ModrinthClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .user_agent(concat!("SDLauncher/", env!("CARGO_PKG_VERSION"), " (SD Gaming)"))
            .build()
            .unwrap_or_default();
        Self { http }
    }

    /// Search Modrinth projects by query, type, optional MC version and loader.
    pub async fn search(
        &self,
        query: &str,
        project_type: ProjectType,
        game_version: Option<&str>,
        loader: Option<&str>,
        limit: u32,
    ) -> Result<SearchResponse> {
        let mut facets = vec![format!("[\"project_type:{}\"]", project_type.as_api_str())];
        if let Some(gv) = game_version {
            facets.push(format!("[\"versions:{gv}\"]"));
        }
        if let Some(ld) = loader {
            facets.push(format!("[\"categories:{ld}\"]"));
        }
        let facets_json = format!("[{}]", facets.join(","));
        let q = utf8_percent_encode(query, NON_ALPHANUMERIC);
        let f = utf8_percent_encode(&facets_json, NON_ALPHANUMERIC);
        let url = format!("{API_BASE}/search?query={q}&facets={f}&limit={limit}");
        let resp = self.http.get(&url).send().await?.error_for_status()?;
        Ok(resp.json::<SearchResponse>().await?)
    }

    /// Fetch available versions for a project.
    pub async fn project_versions(
        &self,
        project_id_or_slug: &str,
    ) -> Result<Vec<ProjectVersion>> {
        let url = format!("{API_BASE}/project/{project_id_or_slug}/version");
        let resp = self.http.get(&url).send().await?.error_for_status()?;
        Ok(resp.json::<Vec<ProjectVersion>>().await?)
    }
}
