//! Filesystem layout helpers for SD Launcher.

use std::path::PathBuf;

/// Returns the OS-standard data directory for SD Launcher.
///
/// * Windows: `%APPDATA%\SDGaming\SDLauncher`
/// * macOS:   `~/Library/Application Support/SDGaming/SDLauncher`
/// * Linux:   `~/.local/share/SDGaming/SDLauncher`
pub fn default_root() -> PathBuf {
    if let Some(proj) = directories::ProjectDirs::from("", "SDGaming", "SDLauncher") {
        proj.data_dir().to_path_buf()
    } else {
        PathBuf::from(".sdlauncher")
    }
}

/// Per-installation folders, derived from a chosen root.
#[derive(Debug, Clone)]
pub struct Layout {
    pub root: PathBuf,
    pub minecraft: PathBuf,
    pub versions: PathBuf,
    pub libraries: PathBuf,
    pub assets: PathBuf,
    pub asset_indexes: PathBuf,
    pub natives: PathBuf,
    pub logs: PathBuf,
    pub accounts: PathBuf,
    pub installations: PathBuf,
    pub mods: PathBuf,
    pub resourcepacks: PathBuf,
    pub shaderpacks: PathBuf,
    pub skins: PathBuf,
    pub java: PathBuf,
    pub config: PathBuf,
    pub cache: PathBuf,
}

impl Layout {
    /// Build a [`Layout`] rooted at `root`.
    pub fn new(root: &std::path::Path) -> Self {
        let minecraft = root.join("minecraft");
        Self {
            root: root.to_path_buf(),
            minecraft: minecraft.clone(),
            versions: minecraft.join("versions"),
            libraries: minecraft.join("libraries"),
            assets: minecraft.join("assets"),
            asset_indexes: minecraft.join("assets").join("indexes"),
            natives: minecraft.join("natives"),
            logs: root.join("logs"),
            accounts: root.join("accounts"),
            installations: root.join("installations"),
            mods: root.join("mods"),
            resourcepacks: root.join("resourcepacks"),
            shaderpacks: root.join("shaderpacks"),
            skins: root.join("skins"),
            java: root.join("java"),
            config: root.join("config"),
            cache: root.join("cache"),
        }
    }

    /// Create all directories, returning an error if any cannot be created.
    pub fn ensure(&self) -> std::io::Result<()> {
        for d in [
            &self.root,
            &self.minecraft,
            &self.versions,
            &self.libraries,
            &self.assets,
            &self.asset_indexes,
            &self.natives,
            &self.logs,
            &self.accounts,
            &self.installations,
            &self.mods,
            &self.resourcepacks,
            &self.shaderpacks,
            &self.skins,
            &self.java,
            &self.config,
            &self.cache,
        ] {
            std::fs::create_dir_all(d)?;
        }
        Ok(())
    }

    /// The `mods` folder for a specific installation's game directory.
    pub fn instance_mods(game_dir: &std::path::Path) -> PathBuf {
        game_dir.join("mods")
    }
    pub fn instance_resourcepacks(game_dir: &std::path::Path) -> PathBuf {
        game_dir.join("resourcepacks")
    }
    pub fn instance_shaderpacks(game_dir: &std::path::Path) -> PathBuf {
        game_dir.join("shaderpacks")
    }
}
