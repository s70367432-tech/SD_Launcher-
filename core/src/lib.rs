//! # SD Launcher Core
//!
//! `sd_launcher_core` is the full business-logic library behind **SD Launcher**,
//! a professional Minecraft Java Edition launcher for Windows.
//!
//! Everything that is not OS-windowing lives here so it can be unit-tested and
//! reused by the native desktop GUI (built with `egui`/`eframe`, a GPUI-compatible
//! native Rust UI framework) as well as by the headless `sd-cli` tool.
//!
//! Major subsystems:
//! * [`accounts`]      – Microsoft OAuth (device-code) + Xbox Live + XSTS + Minecraft Services, plus offline accounts.
//! * [`minecraft`]     – version manifests, asset/library verification and launch-argument generation.
//! * [`loaders`]       – Fabric, Quilt, Forge, NeoForge and Vanilla installation.
//! * [`modrinth`]      – official Modrinth API client (search, project, versions, dependencies).
//! * [`mods`], [`resourcepacks`], [`shaders`], [`skins`] – content managers.
//! * [`ram`], [`optimizer`], [`java`] – hardware-aware performance & runtime management.
//! * [`download`]      – async download manager with progress, integrity checks and safe extraction.
//! * [`console`]       – live Minecraft process management, separate from OS shell execution.
//! * [`profiles`]      – custom installations/profiles.

pub mod accounts;
pub mod config;
pub mod console;
pub mod crypto;
pub mod download;
pub mod error;
pub mod java;
pub mod loaders;
pub mod minecraft;
pub mod modrinth;
pub mod modrinth_pack;
pub mod mods;
pub mod optimizer;
pub mod paths;
pub mod profiles;
pub mod ram;
pub mod resourcepacks;
pub mod shaders;
pub mod skins;
pub mod state;
pub mod util;

pub use error::{Error, Progress, ProgressPhase, ProgressCallback, Result};
