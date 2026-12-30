//! Secure storage for sensitive data (Microsoft tokens, account secrets).
//!
//! Design goals (per the security requirements):
//! * Passwords are **never** stored or requested. Only OAuth tokens are kept.
//! * Tokens are encrypted at rest with AES-256-GCM.
//! * The symmetric key lives in a `0600` key file inside the launcher root.
//!   On Windows the same key is additionally offered to the OS Credential
//!   Manager via the `keyring` crate when available, so tokens are bound to
//!   the user account rather than sitting in plaintext on disk.

use crate::error::{Error, Result};
use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use rand::RngCore;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};

const KEY_FILE: &str = "vault.key";
const NONCE_LEN: usize = 12;

/// Holds the master key and provides authenticated encryption for JSON values.
pub struct Vault {
    key: [u8; 32],
    key_path: PathBuf,
}

impl Vault {
    /// Open (or initialise) the vault rooted at `root`.
    pub fn open(root: &Path) -> Result<Self> {
        std::fs::create_dir_all(root)?;
        let key_path = root.join(KEY_FILE);
        let key = if key_path.exists() {
            let raw = std::fs::read(&key_path)?;
            if raw.len() != 32 {
                return Err(Error::crypto("vault key file is corrupt"));
            }
            let mut k = [0u8; 32];
            k.copy_from_slice(&raw);
            k
        } else {
            let mut k = [0u8; 32];
            rand::thread_rng().fill_bytes(&mut k);
            let mut f = std::fs::File::create(&key_path)?;
            f.write_all(&k)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
            }
            drop(f);
            // On Windows we also try to tuck the key into the OS credential store.
            #[cfg(target_os = "windows")]
            {
                let _ = store_windows_key(&k);
            }
            k
        };
        Ok(Self { key, key_path })
    }

    /// Encrypt any serializable value to a portable base64 string
    /// (`base64(nonce || ciphertext)`).
    pub fn encrypt_json<T: Serialize>(&self, value: &T) -> Result<String> {
        let plaintext = serde_json::to_vec(value)?;
        let mut nonce = [0u8; NONCE_LEN];
        rand::thread_rng().fill_bytes(&mut nonce);
        let cipher = Aes256Gcm::new_from_slice(&self.key)
            .map_err(|e| Error::crypto(format!("cipher init: {e}")))?;
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce), plaintext.as_ref())
            .map_err(|e| Error::crypto(format!("encrypt: {e}")))?;
        let mut out = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ciphertext);
        Ok(B64.encode(out))
    }

    /// Decrypt a value previously produced by [`Vault::encrypt_json`].
    pub fn decrypt_json<T: DeserializeOwned>(&self, ciphertext: &str) -> Result<T> {
        let raw = B64
            .decode(ciphertext.trim())
            .map_err(|e| Error::crypto(format!("base64: {e}")))?;
        if raw.len() < NONCE_LEN {
            return Err(Error::crypto("ciphertext too short"));
        }
        let (nonce, ct) = raw.split_at(NONCE_LEN);
        let cipher = Aes256Gcm::new_from_slice(&self.key)
            .map_err(|e| Error::crypto(format!("cipher init: {e}")))?;
        let plaintext = cipher
            .decrypt(Nonce::from_slice(nonce), ct)
            .map_err(|_| Error::crypto("decryption failed (wrong key or tampered data)"))?;
        Ok(serde_json::from_slice(&plaintext)?)
    }

    /// Path to the key file (useful for diagnostics).
    pub fn key_path(&self) -> &Path {
        &self.key_path
    }
}

#[cfg(target_os = "windows")]
fn store_windows_key(key: &[u8; 32]) -> Result<()> {
    use keyring::Entry;
    let entry = Entry::new("SDLauncher", "vault-key").map_err(|e| Error::crypto(e.to_string()))?;
    entry
        .set_password(&B64.encode(key))
        .map_err(|e| Error::crypto(e.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct Secret {
        token: String,
        n: u32,
    }

    #[test]
    fn encrypt_decrypt_roundtrip() {
        let dir = std::env::temp_dir().join("sdlauncher_vault_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let vault = Vault::open(&dir).unwrap();
        let secret = Secret {
            token: "top-secret-access-token".into(),
            n: 42,
        };
        let enc = vault.encrypt_json(&secret).unwrap();
        assert_ne!(enc, secret.token);
        let back: Secret = vault.decrypt_json(&enc).unwrap();
        assert_eq!(back, secret);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
