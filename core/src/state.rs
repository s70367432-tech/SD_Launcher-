//! Top-level launcher application state tying together config, accounts,
//! installations, console and detected hardware.

use crate::accounts::AccountStore;
use crate::config::AppConfig;
use crate::console::ConsoleBuffer;
use crate::error::Result;
use crate::paths::{default_root, Layout};
use crate::profiles::InstallationStore;

pub struct AppState {
    pub layout: Layout,
    pub config: AppConfig,
    pub accounts: AccountStore,
    pub installations: InstallationStore,
    pub console: ConsoleBuffer,
}

impl AppState {
    /// Load launcher state from the default platform data directory.
    pub fn load_default() -> Result<Self> {
        let root = default_root();
        Self::load_at(root)
    }

    /// Load launcher state from an explicit root directory (useful for tests).
    pub fn load_at(root: std::path::PathBuf) -> Result<Self> {
        let layout = Layout::new(&root);
        layout.ensure()?;
        let config = AppConfig::load(&layout);
        let accounts = AccountStore::load(&layout)?;
        let mut installations = InstallationStore::load(&layout)?;
        installations.ensure_default(config.default_ram_mb);

        // Repair a missing/stale selection so every page has an active instance.
        if installations.selected().is_none() {
            installations.selected = installations.installations.first().map(|p| p.id.clone());
        }

        // Create each instance's folders on first launch. Without these folders,
        // Mods / Resource Packs / Shaders appear empty and imports can fail.
        for profile in &installations.installations {
            std::fs::create_dir_all(profile.game_directory(&layout))?;
            std::fs::create_dir_all(profile.mods_dir(&layout))?;
            std::fs::create_dir_all(profile.resourcepacks_dir(&layout))?;
            std::fs::create_dir_all(profile.shaderpacks_dir(&layout))?;
        }

        // Persist the generated default profile and any repaired selection.
        installations.save(&layout)?;

        Ok(Self {
            layout,
            config,
            accounts,
            installations,
            console: ConsoleBuffer::default(),
        })
    }
}
