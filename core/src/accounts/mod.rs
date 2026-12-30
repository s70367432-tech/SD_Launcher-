//! Account management: Microsoft (online) and offline accounts.

pub mod microsoft;
pub mod offline;

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};

pub use microsoft::{AuthEvent, MicrosoftAccount, SkinRef};
pub use offline::OfflineAccount;

/// A unified account, either online (Microsoft) or offline.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Account {
    Microsoft(MicrosoftAccount),
    Offline(OfflineAccount),
}

impl Account {
    /// Stable local id used by the launcher.
    pub fn id(&self) -> &str {
        match self {
            Account::Microsoft(a) => &a.id,
            Account::Offline(a) => &a.id,
        }
    }

    /// Display username.
    pub fn username(&self) -> &str {
        match self {
            Account::Microsoft(a) => &a.username,
            Account::Offline(a) => &a.username,
        }
    }

    /// Player UUID (with dashes), or offline UUID for offline accounts.
    pub fn uuid(&self) -> &str {
        match self {
            Account::Microsoft(a) => &a.uuid,
            Account::Offline(a) => &a.uuid,
        }
    }

    /// Avatar image URL, if any.
    pub fn avatar_url(&self) -> Option<&str> {
        match self {
            Account::Microsoft(a) => Some(&a.avatar_url),
            Account::Offline(_) => None,
        }
    }

    /// True for online Microsoft accounts.
    pub fn is_online(&self) -> bool {
        matches!(self, Account::Microsoft(_))
    }

    /// True for offline accounts (cannot authenticate online).
    pub fn is_offline(&self) -> bool {
        matches!(self, Account::Offline(_))
    }

    /// Mark the account as "last used now". Mainly relevant for offline/ms. (no-op placeholder for API symmetry)
    pub fn touch(&mut self) {}
}

/// The encrypted, on-disk account store.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct AccountStore {
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub selected: Option<String>,
}

impl AccountStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Load accounts from the encrypted account store. Missing files start empty.
    pub fn load(layout: &crate::paths::Layout) -> Result<Self> {
        let path = layout.accounts.join("accounts.enc");
        if !path.exists() {
            return Ok(Self::new());
        }
        let encrypted = std::fs::read_to_string(path)?;
        let vault = crate::crypto::Vault::open(&layout.accounts)?;
        vault.decrypt_json(&encrypted)
    }

    /// Save accounts encrypted at rest using the launcher vault.
    pub fn save(&self, layout: &crate::paths::Layout) -> Result<()> {
        std::fs::create_dir_all(&layout.accounts)?;
        let vault = crate::crypto::Vault::open(&layout.accounts)?;
        let encrypted = vault.encrypt_json(self)?;
        std::fs::write(layout.accounts.join("accounts.enc"), encrypted)?;
        Ok(())
    }

    /// Borrow all stored accounts for display.
    pub fn all(&self) -> &[Account] {
        &self.accounts
    }

    /// Add an account (replacing any with the same id) and select it.
    pub fn add(&mut self, account: Account) {
        let id = account.id().to_string();
        self.accounts.retain(|a| a.id() != id);
        self.accounts.push(account);
        self.selected = Some(id);
    }

    pub fn remove(&mut self, id: &str) -> Result<()> {
        let before = self.accounts.len();
        self.accounts.retain(|a| a.id() != id);
        if self.accounts.len() == before {
            return Err(Error::AccountNotFound(id.into()));
        }
        if self.selected.as_deref() == Some(id) {
            self.selected = self.accounts.first().map(|a| a.id().to_string());
        }
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<&Account> {
        self.accounts
            .iter()
            .find(|a| a.id() == id)
            .ok_or_else(|| Error::AccountNotFound(id.into()))
    }

    pub fn selected(&self) -> Option<&Account> {
        self.selected
            .as_ref()
            .and_then(|id| self.accounts.iter().find(|a| a.id() == id))
    }

    pub fn set_selected(&mut self, id: &str) -> Result<()> {
        if !self.accounts.iter().any(|a| a.id() == id) {
            return Err(Error::AccountNotFound(id.into()));
        }
        self.selected = Some(id.into());
        Ok(())
    }

    /// All Microsoft accounts.
    pub fn microsoft_accounts(&self) -> Vec<&MicrosoftAccount> {
        self.accounts
            .iter()
            .filter_map(|a| match a {
                Account::Microsoft(m) => Some(m),
                _ => None,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_add_select_remove() {
        let mut store = AccountStore::new();
        let off = Account::Offline(offline::create("Tester").unwrap());
        let id = off.id().to_string();
        store.add(off);
        assert_eq!(store.selected(), store.get(&id).ok());
        store.remove(&id).unwrap();
        assert!(store.accounts.is_empty());
        assert!(store.selected().is_none());
    }
}
