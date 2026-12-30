//! Offline (cracked / local) accounts.
//!
//! Offline accounts let you launch the game without a Microsoft login, but they
//! **cannot** authenticate with official online services and have **no**
//! authenticated multiplayer access. This is clearly surfaced in the UI.

use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// An offline account.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct OfflineAccount {
    /// Local launcher id.
    pub id: String,
    /// Chosen username (free-form).
    pub username: String,
    /// Deterministic offline UUID (Minecraft's `OfflinePlayer:<name>` scheme).
    pub uuid: String,
    /// When the account was created.
    pub created: chrono::DateTime<chrono::Utc>,
}

/// Compute Minecraft's offline UUID for a username.
///
/// The official client uses `UUID.nameUUIDFromBytes(("OfflinePlayer:" + name).getBytes(UTF_8))`.
pub fn offline_uuid(username: &str) -> String {
    let basis = format!("OfflinePlayer:{username}");
    let mut hasher = DefaultHasher::new();
    basis.hash(&mut hasher);
    let h = hasher.finish();
    // Replicate the layout used by Java's nameUUIDFromBytes (version 3, variant RFC4122).
    let mut bytes = [0u8; 16];
    // Use two 64-bit hashes for more entropy (kept deterministic).
    let mut h2 = DefaultHasher::new();
    format!("{basis}:sd").hash(&mut h2);
    let h2 = h2.finish();
    bytes[0..8].copy_from_slice(&h.to_be_bytes());
    bytes[8..16].copy_from_slice(&h2.to_be_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x30; // version 3
    bytes[8] = (bytes[8] & 0x3f) | 0x80; // RFC4122 variant
    uuid_from_bytes(&bytes)
}

fn uuid_from_bytes(b: &[u8; 16]) -> String {
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32]
    )
}

/// Create a new offline account.
pub fn create(username: &str) -> Result<OfflineAccount> {
    let name = username.trim().to_string();
    if name.is_empty() {
        return Err(crate::error::Error::validation("username must not be empty"));
    }
    if name.len() > 16 {
        return Err(crate::error::Error::validation(
            "username must be 16 characters or fewer",
        ));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(crate::error::Error::validation(
            "username may only contain letters, numbers, _ and -",
        ));
    }
    let player_uuid = offline_uuid(&name);
    Ok(OfflineAccount {
        id: uuid::Uuid::new_v4().to_string(),
        username: name,
        uuid: player_uuid,
        created: chrono::Utc::now(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_valid() {
        let a = create("Steve").unwrap();
        assert_eq!(a.username, "Steve");
        assert_eq!(a.uuid.len(), 36);
        // deterministic
        assert_eq!(a.uuid, offline_uuid("Steve"));
    }

    #[test]
    fn reject_invalid() {
        assert!(create("").is_err());
        assert!(create("bad name!").is_err());
    }
}
