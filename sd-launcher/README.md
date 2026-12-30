# SD LAUNCHER

**Ultimate Professional Minecraft Java Edition Launcher for Windows (Rust)**
Developer Brand: **SD GAMING**

SD LAUNCHER is a modular, asynchronous Minecraft Java Edition launcher written in pure **Rust** with a native desktop UI (**egui/eframe** — compatible with GPUI-style native desktop requirements). Java is used only as the Minecraft game runtime.

## Architecture

```
sd-launcher/
├── Cargo.toml                 # Workspace manifest (core + gui)
├── core/                      # sd_launcher_core library + sd-cli binary
│   └── src/
│       ├── accounts/          # Microsoft OAuth (device code → XBL → XSTS → MC) + Offline
│       ├── minecraft/         # Manifest, libraries, assets, version installer, launch args
│       ├── crypto.rs          # AES-256-GCM vault for token storage
│       ├── download.rs        # Resumable, cancellable, SHA-1 verified downloads + safe ZIP extract
│       ├── ram.rs             # RAM presets, detection & safety validation
│       ├── optimizer.rs       # Auto PC hardware detection & LOW/MEDIUM/HIGH profiles
│       ├── java.rs            # Java runtime detection, probing & compatibility
│       ├── modrinth.rs        # Official Modrinth API v2 client
│       ├── mods.rs            # Per-instance mod manager
│       ├── resourcepacks.rs   # Resource pack manager (ZIP validated)
│       ├── shaders.rs         # Shader manager + Iris compatibility check
│       ├── skins.rs           # Skin PNG validation, import/export
│       ├── console.rs         # Bounded live log buffer with search & export
│       ├── loaders.rs         # Fabric / Quilt / Forge / NeoForge / Vanilla metadata
│       ├── profiles.rs        # Custom installations & profile persistence
│       ├── config.rs          # AppConfig persistence & validation
│       └── bin/sdcli.rs       # Headless CLI exercising core logic
├── gui/                       # sd_launcher_gui (SDLauncher.exe) — 12-item sidebar UI
├── installer/windows/         # NSIS installer script (SDLauncher-Setup.exe)
└── .github/workflows/         # GitHub Actions Windows 64-bit build workflow
```

## Build Instructions (Windows 10/11 64-bit)

Prerequisites:
- [Rust](https://rustup.rs/) (stable, MSVC toolchain: `x86_64-pc-windows-msvc`)
- Optional: [NSIS](https://nsis.sourceforge.io/) to build `SDLauncher-Setup.exe`

```powershell
# Run core tests
cargo test -p sd_launcher_core

# Run headless CLI check
cargo run -p sd_launcher_core --bin sd-cli

# Build Windows executable
cargo build --release -p sd_launcher_gui --bin SDLauncher
# Output: target\release\SDLauncher.exe

# Build Windows installer (requires NSIS)
makensis installer\windows\SDLauncher.nsi
# Output: installer\windows\SDLauncher-Setup.exe
```

## Environment Note (Rule #24)

This sandbox environment runs **Linux 6.1 (x86_64) without a display server, root access, GL/Wayland dev libraries, or a Windows cross-compile toolchain / NSIS**. Therefore:
- No `SDLauncher.exe` or `SDLauncher-Setup.exe` binaries were generated in this sandbox.
- The complete, buildable Rust workspace, NSIS installer script, and GitHub Actions Windows build workflow are provided so you can build both executables directly on Windows or via CI.

## Security
- Never stores Microsoft passwords.
- Authentication tokens are encrypted at rest with AES-256-GCM (`crypto::Vault`).
- All ZIP extractions guard against path traversal (Zip Slip).
- Auto PC Optimizer never disables Windows Defender or system services.
