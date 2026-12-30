//! RAM allocation presets, system memory detection and safety validation.

use crate::error::{Error, Result};
use sysinfo::System;

/// Built-in RAM presets in MiB (as specified in the SD Launcher design).
pub const RAM_PRESETS_MB: &[u64] = &[512, 1024, 1536, 2048, 2560, 3072, 4096];

/// Default RAM allocation in MiB.
pub const DEFAULT_RAM_MB: u64 = 2048;

/// Snapshot of system memory in MiB.
#[derive(Clone, Debug)]
pub struct MemoryInfo {
    pub total_mb: u64,
    pub available_mb: u64,
    pub recommended_mb: u64,
    pub max_safe_mb: u64,
}

/// Detect installed and available RAM on the host machine.
pub fn detect_memory() -> MemoryInfo {
    let mut sys = System::new();
    sys.refresh_memory();
    let total_mb = sys.total_memory() / (1024 * 1024);
    let available_mb = sys.available_memory() / (1024 * 1024);
    compute_recommendations(total_mb, available_mb)
}

/// Compute recommended and maximum safe JVM heap sizes from total/available RAM.
/// Always reserves headroom for the OS so Windows/Linux stays responsive.
pub fn compute_recommendations(total_mb: u64, available_mb: u64) -> MemoryInfo {
    let os_reserve = if total_mb >= 16_384 {
        4096
    } else if total_mb >= 8_192 {
        2048
    } else {
        (total_mb / 3).max(512)
    };
    let max_safe_mb = total_mb.saturating_sub(os_reserve).max(512);
    let recommended_mb = if total_mb >= 16_384 {
        4096
    } else if total_mb >= 8_192 {
        3072
    } else if total_mb >= 4_096 {
        2048
    } else {
        1024
    }
    .min(max_safe_mb);
    MemoryInfo {
        total_mb,
        available_mb,
        recommended_mb,
        max_safe_mb,
    }
}

/// Validate a requested RAM allocation (in MiB) against host memory.
/// Returns `Ok(warnings)` or `Err` if unsafe/invalid.
pub fn validate_ram(requested_mb: u64, info: &MemoryInfo) -> Result<Vec<String>> {
    if requested_mb < 512 {
        return Err(Error::validation("RAM allocation must be at least 512 MB."));
    }
    if requested_mb > info.max_safe_mb {
        return Err(Error::validation(format!(
            "RAM allocation ({requested_mb} MB) exceeds the safe maximum ({} MB) for this PC ({} MB installed).",
            info.max_safe_mb, info.total_mb
        )));
    }
    let mut warnings = Vec::new();
    if requested_mb > info.available_mb && info.available_mb > 0 {
        warnings.push(format!(
            "Requested {requested_mb} MB exceeds currently available RAM ({} MB). Consider closing other apps.",
            info.available_mb
        ));
    }
    Ok(warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_bounds() {
        let info = compute_recommendations(16_384, 8_192);
        assert!(validate_ram(256, &info).is_err());
        assert!(validate_ram(2048, &info).is_ok());
        assert!(validate_ram(15_000, &info).is_err());
    }

    #[test]
    fn warns_when_exceeding_available() {
        let info = compute_recommendations(8_192, 1_024);
        let w = validate_ram(2048, &info).unwrap();
        assert!(!w.is_empty());
    }
}
