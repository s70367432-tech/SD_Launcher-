//! Error types used across the SD Launcher core library.

use std::path::PathBuf;

/// The unified error type for SD Launcher operations.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON (de)serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("YAML (de)serialization error: {0}")]
    Yaml(#[from] serde_yaml::Error),

    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("URL parse error: {0}")]
    Url(#[from] url::ParseError),

    #[error("UTF-8 error: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),

    #[error("base64 error: {0}")]
    Base64(#[from] base64::DecodeError),

    #[error("cryptographic error: {0}")]
    Crypto(String),

    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("invalid zip entry path (possible path traversal): {0}")]
    UnsafeZipEntry(String),

    #[error("network error: {0}")]
    Network(String),

    #[error("authentication error: {0}")]
    Auth(String),

    #[error("authorization required: please sign in with a Microsoft account")]
    AuthRequired,

    #[error("Minecraft ownership not found for this Microsoft account")]
    NoMinecraftOwnership,

    #[error("integrity check failed for {file}: expected {expected}, got {actual}")]
    Integrity {
        file: String,
        expected: String,
        actual: String,
    },

    #[error("download failed: {0}")]
    Download(String),

    #[error("missing required file: {0}")]
    MissingFile(PathBuf),

    #[error("version {0} not found in manifest")]
    VersionNotFound(String),

    #[error("java runtime not found: {0}")]
    JavaNotFound(String),

    #[error("java incompatible: {0}")]
    JavaIncompatible(String),

    #[error("installation '{0}' not found")]
    InstallationNotFound(String),

    #[error("account '{0}' not found")]
    AccountNotFound(String),

    #[error("mod loader '{0}' is not supported")]
    UnsupportedLoader(String),

    #[error("validation error: {0}")]
    Validation(String),

    #[error("not supported on this platform: {0}")]
    UnsupportedPlatform(String),

    #[error("operation cancelled")]
    Cancelled,

    #[error("Modrinth API error ({status}): {message}")]
    Modrinth { status: u16, message: String },

    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn crypto(msg: impl Into<String>) -> Self {
        Error::Crypto(msg.into())
    }
    pub fn other(msg: impl Into<String>) -> Self {
        Error::Other(msg.into())
    }
    pub fn validation(msg: impl Into<String>) -> Self {
        Error::Validation(msg.into())
    }
}

/// Convenience `Result` alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// A progress report produced by long-running operations (downloads, installs).
#[derive(Debug, Clone)]
pub struct Progress {
    pub id: String,
    pub label: String,
    pub bytes_downloaded: u64,
    pub bytes_total: Option<u64>,
    pub bytes_per_sec: f64,
    pub phase: ProgressPhase,
    /// 0.0 .. 1.0 when total is known.
    pub fraction: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgressPhase {
    Queued,
    Connecting,
    Downloading,
    Verifying,
    Extracting,
    Installing,
    Done,
    Failed,
    Cancelled,
}

impl Progress {
    pub fn percent(&self) -> Option<u8> {
        self.fraction.map(|f| (f.clamp(0.0, 1.0) * 100.0).round() as u8)
    }

    pub fn eta_seconds(&self) -> Option<u64> {
        let total = self.bytes_total?;
        if self.bytes_per_sec <= 0.0 {
            return None;
        }
        let remaining = total.saturating_sub(self.bytes_downloaded);
        Some((remaining as f64 / self.bytes_per_sec).ceil() as u64)
    }
}

/// A callback type used to report progress from async operations.
pub type ProgressCallback = std::sync::Arc<dyn Fn(&Progress) + Send + Sync>;
