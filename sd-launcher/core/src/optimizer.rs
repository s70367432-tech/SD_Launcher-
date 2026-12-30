//! Auto PC hardware detection and optimization profiles (LOW / MEDIUM / HIGH).
//! Never modifies OS security settings, Defender or system services.

use serde::{Deserialize, Serialize};
use sysinfo::System;

/// Detected host hardware summary.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HardwareInfo {
    pub cpu_name: String,
    pub cpu_cores: usize,
    pub cpu_threads: usize,
    pub total_ram_mb: u64,
    pub available_ram_mb: u64,
    pub gpu_name: String,
    pub os_name: String,
    pub os_version: String,
}

/// Automatic optimization tier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OptimizationTier {
    LowEnd,
    Medium,
    HighEnd,
}

impl std::fmt::Display for OptimizationTier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OptimizationTier::LowEnd => write!(f, "LOW-END PC"),
            OptimizationTier::Medium => write!(f, "MEDIUM PC"),
            OptimizationTier::HighEnd => write!(f, "HIGH-END PC"),
        }
    }
}

/// Recommended Minecraft & Sodium settings for a tier.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OptimizationProfile {
    pub tier: OptimizationTier,
    pub ram_mb: u64,
    pub render_distance: u32,
    pub simulation_distance: u32,
    pub graphics: String,
    pub particles: String,
    pub entity_distance_percent: u32,
    pub sodium_settings: Vec<String>,
    pub performance_notes: Vec<String>,
}

/// Scan the local PC for CPU, RAM, OS and (best-effort) GPU info.
pub fn scan_hardware() -> HardwareInfo {
    let mut sys = System::new_all();
    sys.refresh_all();

    let cpu_name = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown CPU".into());
    let cpu_cores = sys.physical_core_count().unwrap_or_else(|| sys.cpus().len().max(1));
    let cpu_threads = sys.cpus().len().max(1);
    let total_ram_mb = sys.total_memory() / (1024 * 1024);
    let available_ram_mb = sys.available_memory() / (1024 * 1024);
    let os_name = System::name().unwrap_or_else(|| std::env::consts::OS.into());
    let os_version = System::os_version().unwrap_or_else(|| "Unknown".into());
    let gpu_name = detect_gpu_best_effort();

    HardwareInfo {
        cpu_name,
        cpu_cores,
        cpu_threads,
        total_ram_mb,
        available_ram_mb,
        gpu_name,
        os_name,
        os_version,
    }
}

fn detect_gpu_best_effort() -> String {
    #[cfg(windows)]
    {
        if let Ok(out) = std::process::Command::new("wmic")
            .args(["path", "win32_VideoController", "get", "name"])
            .output()
        {
            let txt = String::from_utf8_lossy(&out.stdout);
            if let Some(line) = txt.lines().skip(1).map(str::trim).find(|l| !l.is_empty()) {
                return line.to_string();
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(out) = std::process::Command::new("sh")
            .args(["-c", "lspci 2>/dev/null | grep -iE 'vga|3d|display' | head -n1"])
            .output()
        {
            let txt = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !txt.is_empty() {
                return txt;
            }
        }
    }
    "Unknown GPU".into()
}

/// Classify hardware into LOW-END / MEDIUM / HIGH-END and produce recommendations.
pub fn recommend(hw: &HardwareInfo) -> OptimizationProfile {
    let tier = if hw.total_ram_mb >= 16_000 && hw.cpu_cores >= 6 {
        OptimizationTier::HighEnd
    } else if hw.total_ram_mb >= 8_000 && hw.cpu_cores >= 4 {
        OptimizationTier::Medium
    } else {
        OptimizationTier::LowEnd
    };
    profile_for_tier(tier, hw.total_ram_mb)
}

/// Build the default optimization profile for a given tier.
pub fn profile_for_tier(tier: OptimizationTier, total_ram_mb: u64) -> OptimizationProfile {
    match tier {
        OptimizationTier::LowEnd => OptimizationProfile {
            tier,
            ram_mb: (total_ram_mb / 2).clamp(1024, 2048),
            render_distance: 8,
            simulation_distance: 6,
            graphics: "Fast".into(),
            particles: "Minimal".into(),
            entity_distance_percent: 50,
            sodium_settings: vec![
                "Use chunk builder: threaded".into(),
                "Enable entity culling".into(),
                "Enable fog occlusion".into(),
                "Leaves quality: fast".into(),
            ],
            performance_notes: vec![
                "Install Sodium + Lithium + FerriteCore on Fabric for major FPS gains.".into(),
                "Avoid heavy shaders on low-end hardware.".into(),
            ],
        },
        OptimizationTier::Medium => OptimizationProfile {
            tier,
            ram_mb: 3072.min(total_ram_mb.saturating_sub(2048).max(1024)),
            render_distance: 12,
            simulation_distance: 8,
            graphics: "Fancy".into(),
            particles: "Decreased".into(),
            entity_distance_percent: 100,
            sodium_settings: vec![
                "Chunk update threads: auto".into(),
                "Enable block face culling".into(),
                "Enable entity culling".into(),
                "Clouds quality: fast".into(),
            ],
            performance_notes: vec![
                "Suitable for light/medium shaders with Iris + Sodium.".into(),
            ],
        },
        OptimizationTier::HighEnd => OptimizationProfile {
            tier,
            ram_mb: 4096.min(total_ram_mb.saturating_sub(4096).max(2048)),
            render_distance: 18,
            simulation_distance: 12,
            graphics: "Fabulous!".into(),
            particles: "All".into(),
            entity_distance_percent: 150,
            sodium_settings: vec![
                "Chunk update threads: auto".into(),
                "Enable always defer chunk updates".into(),
                "Enable compact vertex format".into(),
            ],
            performance_notes: vec![
                "Capable of high-preset shaders with Iris + Sodium + Distant Horizons.".into(),
            ],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_all_tiers() {
        let low = HardwareInfo {
            cpu_name: "Dual".into(), cpu_cores: 2, cpu_threads: 4,
            total_ram_mb: 4096, available_ram_mb: 2048,
            gpu_name: "iGPU".into(), os_name: "Windows".into(), os_version: "10".into(),
        };
        assert_eq!(recommend(&low).tier, OptimizationTier::LowEnd);

        let mid = HardwareInfo {
            cpu_name: "Quad".into(), cpu_cores: 4, cpu_threads: 8,
            total_ram_mb: 8192, available_ram_mb: 4096,
            gpu_name: "GTX".into(), os_name: "Windows".into(), os_version: "11".into(),
        };
        assert_eq!(recommend(&mid).tier, OptimizationTier::Medium);

        let high = HardwareInfo {
            cpu_name: "Octa".into(), cpu_cores: 8, cpu_threads: 16,
            total_ram_mb: 32768, available_ram_mb: 20000,
            gpu_name: "RTX".into(), os_name: "Windows".into(), os_version: "11".into(),
        };
        assert_eq!(recommend(&high).tier, OptimizationTier::HighEnd);
    }
}
