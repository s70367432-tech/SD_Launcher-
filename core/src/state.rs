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
        Ok(Self {
            layout,
            config,
            accounts,
            installations,
            console: ConsoleBuffer::default(),
        })
    }
}
