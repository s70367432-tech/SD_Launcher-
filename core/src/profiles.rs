//! Custom installations / profiles. Each profile owns its own settings and,
//! optionally, its own game directory, mods, resource packs and shaders.

use crate::error::{Error, Result};
use crate::paths::Layout;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::str::FromStr;

/// Supported mod loaders.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ModLoader {
    #[default]
    Vanilla,
    Fabric,
    Forge,
    NeoForge,
    Quilt,
}

impl ModLoader {
    pub fn as_str(&self) -> &'static str {
        match self {
            ModLoader::Vanilla => "vanilla",
            ModLoader::Fabric => "fabric",
            ModLoader::Forge => "forge",
            ModLoader::NeoForge => "neoforge",
            ModLoader::Quilt => "quilt",
        }
    }

    pub fn all() -> &'static [ModLoader] {
        &[
            ModLoader::Vanilla,
            ModLoader::Fabric,
            ModLoader::Forge,
            ModLoader::NeoForge,
            ModLoader::Quilt,
        ]
    }

    /// Whether this loader requires an external installer step.
    pub fn needs_installer(&self) -> bool {
        matches!(self, ModLoader::Forge | ModLoader::NeoForge)
    }
}

impl FromStr for ModLoader {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        match s.to_ascii_lowercase().as_str() {
            "vanilla" => Ok(ModLoader::Vanilla),
            "fabric" => Ok(ModLoader::Fabric),
            "forge" => Ok(ModLoader::Forge),
            "neoforge" => Ok(ModLoader::NeoForge),
            "quilt" => Ok(ModLoader::Quilt),
            other => Err(Error::UnsupportedLoader(other.into())),
        }
    }
}

impl std::fmt::Display for ModLoader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A single installation (profile).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Installation {
    /// Stable id.
    pub id: String,
    /// User-facing name.
    pub name: String,
    /// Target Minecraft version id (e.g. `1.20.4` or a snapshot).
    pub version_id: String,
    /// Mod loader.
    #[serde(default)]
    pub loader: ModLoader,
    /// Specific loader version (e.g. `0.15.0`), if applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loader_version: Option<String>,
    /// Reference to a [`crate::java::JavaRuntime`] id, or None for auto-detect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub java_id: Option<String>,
    /// Allocated RAM in MiB.
    #[serde(default = "default_ram")]
    pub ram_mb: u32,
    /// Explicit game directory; None means `<root>/installations/<id>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_dir: Option<String>,
    /// Extra JVM arguments.
    #[serde(default)]
    pub jvm_args: Vec<String>,
    /// Extra Minecraft game arguments.
    #[serde(default)]
    pub game_args: Vec<String>,
    /// Last played timestamp.
    #[serde(default)]
    pub last_played: Option<chrono::DateTime<chrono::Utc>>,
    /// Creation timestamp.
    pub created: chrono::DateTime<chrono::Utc>,
    /// Icon (emoji or path), cosmetic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

fn default_ram() -> u32 {
    2048
}

impl Installation {
    /// Resolve the game directory for this installation.
    pub fn game_directory(&self, layout: &Layout) -> PathBuf {
        if let Some(d) = &self.game_dir {
            PathBuf::from(d)
        } else {
            layout.installations.join(&self.id)
        }
    }

    /// Mods folder for this installation.
    pub fn mods_dir(&self, layout: &Layout) -> PathBuf {
        self.game_directory(layout).join("mods")
    }
    /// Resource packs folder.
    pub fn resourcepacks_dir(&self, layout: &Layout) -> PathBuf {
        self.game_directory(layout).join("resourcepacks")
    }
    /// Shader packs folder.
    pub fn shaderpacks_dir(&self, layout: &Layout) -> PathBuf {
        self.game_directory(layout).join("shaderpacks")
    }

    /// Record that the installation was just launched.
    pub fn mark_played(&mut self) {
        self.last_played = Some(chrono::Utc::now());
    }
}

/// A collection of installations with CRUD helpers.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct InstallationStore {
    pub installations: Vec<Installation>,
    #[serde(default)]
    pub selected: Option<String>,
}

impl InstallationStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Load installation profiles from disk, starting empty when no file exists.
    pub fn load(layout: &crate::paths::Layout) -> Result<Self> {
        let path = layout.installations.join("installations.json");
        if !path.exists() {
            return Ok(Self::new());
        }
        let data = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&data)?)
    }

    /// Persist installation profiles to disk.
    pub fn save(&self, layout: &crate::paths::Layout) -> Result<()> {
        std::fs::create_dir_all(&layout.installations)?;
        let data = serde_json::to_string_pretty(self)?;
        std::fs::write(layout.installations.join("installations.json"), data)?;
        Ok(())
    }

    /// Create and persist a default Vanilla profile if none exists.
    pub fn ensure_default(&mut self, default_ram_mb: u32) {
        if self.installations.is_empty() {
            let inst = Installation {
                id: uuid::Uuid::new_v4().to_string(),
                name: "Latest Vanilla".into(),
                version_id: "latest-release".into(),
                loader: ModLoader::Vanilla,
                loader_version: None,
                java_id: None,
                ram_mb: default_ram_mb,
                game_dir: None,
                jvm_args: vec![],
                game_args: vec![],
                last_played: None,
                created: chrono::Utc::now(),
                icon: Some("🎮".into()),
            };
            self.installations.push(inst);
            self.selected = self.installations.first().map(|i| i.id.clone());
        }
    }

    pub fn add(&mut self, mut inst: Installation) {
        if inst.id.is_empty() {
            inst.id = uuid::Uuid::new_v4().to_string();
        }
        self.installations.retain(|i| i.id != inst.id);
        let new_id = inst.id.clone();
        self.installations.push(inst);
        if self.selected.is_none() {
            self.selected = Some(new_id);
        }
    }

    pub fn remove(&mut self, id: &str) -> Result<()> {
        let before = self.installations.len();
        self.installations.retain(|i| i.id != id);
        if self.installations.len() == before {
            return Err(Error::InstallationNotFound(id.into()));
        }
        if self.selected.as_deref() == Some(id) {
            self.selected = self.installations.first().map(|i| i.id.clone());
        }
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<&Installation> {
        self.installations
            .iter()
            .find(|i| i.id == id)
            .ok_or_else(|| Error::InstallationNotFound(id.into()))
    }

    pub fn get_mut(&mut self, id: &str) -> Result<&mut Installation> {
        self.installations
            .iter_mut()
            .find(|i| i.id == id)
            .ok_or_else(|| Error::InstallationNotFound(id.into()))
    }

    pub fn selected(&self) -> Option<&Installation> {
        self.selected
            .as_ref()
            .and_then(|id| self.installations.iter().find(|i| i.id == *id))
    }

    pub fn set_selected(&mut self, id: &str) -> Result<()> {
        if !self.installations.iter().any(|i| i.id == id) {
            return Err(Error::InstallationNotFound(id.into()));
        }
        self.selected = Some(id.into());
        Ok(())
    }

    /// Installations sorted by most recently played.
    pub fn recently_played(&self, limit: usize) -> Vec<&Installation> {
        let mut v: Vec<&Installation> = self.installations.iter().collect();
        v.sort_by(|a, b| {
            b.last_played
                .unwrap_or_default()
                .cmp(&a.last_played.unwrap_or_default())
        });
        v.into_iter().take(limit).collect()
    }

    /// Duplicate a profile under a new name.
    pub fn duplicate(&mut self, id: &str, new_name: &str) -> Result<String> {
        let src = self.get(id)?.clone();
        let new_id = uuid::Uuid::new_v4().to_string();
        let mut copy = src;
        copy.id = new_id.clone();
        copy.name = new_name.to_string();
        copy.last_played = None;
        copy.created = chrono::Utc::now();
        self.add(copy);
        Ok(new_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loader_parsing() {
        assert_eq!("Fabric".parse::<ModLoader>().unwrap(), ModLoader::Fabric);
        assert_eq!("neoforge".parse::<ModLoader>().unwrap(), ModLoader::NeoForge);
        assert!("bukkit".parse::<ModLoader>().is_err());
        assert!(ModLoader::Forge.needs_installer());
        assert!(!ModLoader::Fabric.needs_installer());
    }

    #[test]
    fn default_profile_created() {
        let mut s = InstallationStore::new();
        s.ensure_default(2048);
        assert_eq!(s.installations.len(), 1);
        assert!(s.selected().is_some());
    }
}
