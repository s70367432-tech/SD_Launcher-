#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! SD LAUNCHER — Native Rust desktop UI built with egui/eframe.
//!
//! Connects directly to `sd_launcher_core` for real accounts, RAM validation,
//! PC hardware detection & optimization, Modrinth API, mod/pack/shader/skin
//! management, Java detection, live console and Minecraft launch planning.

use eframe::egui;
use sd_launcher_core::accounts::{Account, AuthEvent, MicrosoftAccount};
use sd_launcher_core::optimizer::{self, HardwareInfo, OptimizationProfile};
use sd_launcher_core::ram;
use sd_launcher_core::state::AppState;
use std::sync::mpsc::{self, Receiver};
use std::io::BufRead;

enum AuthMessage { Event(AuthEvent), Finished(Result<MicrosoftAccount, String>) }

struct DownloadFinished {
    message: String,
    profile_id: String,
    minecraft_version: Option<String>,
    loader: Option<(sd_launcher_core::profiles::ModLoader, String)>,
}

/// Exact 12-section sidebar navigation specified for SD LAUNCHER.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Home,
    Versions,
    Installations,
    Modrinth,
    Mods,
    ResourcePacks,
    Shaders,
    Skins,
    Accounts,
    Console,
    Downloads,
    Settings,
}

impl Page {
    const ALL: [Page; 12] = [
        Page::Home,
        Page::Versions,
        Page::Installations,
        Page::Modrinth,
        Page::Mods,
        Page::ResourcePacks,
        Page::Shaders,
        Page::Skins,
        Page::Accounts,
        Page::Console,
        Page::Downloads,
        Page::Settings,
    ];

    fn label(self) -> &'static str {
        match self {
            Page::Home => "Home",
            Page::Versions => "Minecraft Versions",
            Page::Installations => "Installations",
            Page::Modrinth => "Modrinth",
            Page::Mods => "Mods",
            Page::ResourcePacks => "Resource Packs",
            Page::Shaders => "Shaders",
            Page::Skins => "Skins",
            Page::Accounts => "Accounts",
            Page::Console => "Console",
            Page::Downloads => "Downloads",
            Page::Settings => "Settings",
        }
    }
}

struct SdLauncherApp {
    page: Page,
    state: AppState,
    mem: ram::MemoryInfo,
    hardware: HardwareInfo,
    recommendation: OptimizationProfile,
    offline_name: String,
    console_filter: String,
    status: String,
    launch_rx: Option<Receiver<Result<String, String>>>,
    auth_rx: Option<Receiver<AuthMessage>>,
    auth_code: String,
    auth_url: String,
    modrinth_query: String,
    modrinth_type: String,
    modrinth_rx: Option<Receiver<Result<Vec<sd_launcher_core::modrinth::SearchHit>, String>>>,
    modrinth_results: Vec<sd_launcher_core::modrinth::SearchHit>,
    download_rx: Option<Receiver<Result<DownloadFinished, String>>>,
    versions_rx: Option<Receiver<Result<Vec<sd_launcher_core::minecraft::manifest::VersionRef>, String>>>,
    available_versions: Vec<sd_launcher_core::minecraft::manifest::VersionRef>,
    selected_version_id: String,
    import_path: String,
    skin_name: String,
    download_progress_rx: Option<Receiver<String>>,
    download_progress: String,
    download_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    console_rx: Option<Receiver<(bool, String)>>,
    skin_rx: Option<Receiver<Result<String, String>>>,
    skin_model: String,
    selected_skin_preview: Option<std::path::PathBuf>,
    profile_name: String,
    java_runtimes: Vec<sd_launcher_core::java::JavaRuntime>,
}

impl SdLauncherApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let state = AppState::load_default().unwrap_or_else(|_| {
            AppState::load_at(std::env::temp_dir().join("sd-launcher"))
                .expect("failed to initialize launcher state")
        });
        let mem = ram::detect_memory();
        let hardware = optimizer::scan_hardware();
        let recommendation = optimizer::recommend(&hardware);

        // Load Mojang's official version manifest automatically on startup so
        // the version picker is ready without requiring a manual refresh.
        let (versions_tx, versions_rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = (|| -> Result<Vec<sd_launcher_core::minecraft::manifest::VersionRef>, String> {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .enable_all().build().map_err(|e| e.to_string())?;
                runtime.block_on(async {
                    let manifest = sd_launcher_core::minecraft::manifest::fetch_manifest()
                        .await.map_err(|e| e.to_string())?;
                    Ok(manifest.versions)
                })
            })();
            let _ = versions_tx.send(result);
        });

        Self {
            page: Page::Home,
            state,
            mem,
            hardware,
            recommendation,
            offline_name: String::new(),
            console_filter: String::new(),
            status: "Ready".into(),
            launch_rx: None,
            auth_rx: None,
            auth_code: String::new(),
            auth_url: String::new(),
            modrinth_query: String::new(),
            modrinth_type: "Mod".into(),
            modrinth_rx: None,
            modrinth_results: Vec::new(),
            download_rx: None,
            versions_rx: Some(versions_rx),
            available_versions: Vec::new(),
            selected_version_id: String::new(),
            import_path: String::new(),
            skin_name: String::new(),
            download_progress_rx: None,
            download_progress: String::new(),
            download_cancel: None,
            console_rx: None,
            skin_rx: None,
            skin_model: "classic".into(),
            selected_skin_preview: None,
            profile_name: String::new(),
            java_runtimes: sd_launcher_core::java::detect_java_runtimes(),
        }
    }

    fn apply_theme(ctx: &egui::Context) {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = egui::Color32::from_rgb(10, 14, 26);
        visuals.window_fill = egui::Color32::from_rgb(14, 20, 36);
        visuals.faint_bg_color = egui::Color32::from_rgb(20, 28, 48);
        visuals.selection.bg_fill = egui::Color32::from_rgb(37, 99, 235);
        ctx.set_visuals(visuals);
    }
}

impl eframe::App for SdLauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let skin_result = self.skin_rx.as_ref().map(|rx| rx.try_recv());
        match skin_result {
            Some(Ok(result)) => {
                self.status = match result { Ok(message) => message, Err(error) => format!("Skin upload failed: {error}") };
                self.skin_rx = None;
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.status = "Skin upload task stopped unexpectedly.".into();
                self.skin_rx = None;
            }
            _ => {}
        }
        if let Some(rx) = &self.console_rx {
            let messages: Vec<(bool, String)> = rx.try_iter().collect();
            for (is_stderr, message) in messages {
                self.state.console.push(
                    if is_stderr { sd_launcher_core::console::LogLevel::Stderr }
                    else { sd_launcher_core::console::LogLevel::Stdout },
                    message
                );
            }
        }
        let launch_result = self.launch_rx.as_ref().map(|rx| rx.try_recv());
        match launch_result {
            Some(Ok(Ok(message))) => { self.status = message; self.launch_rx = None; }
            Some(Ok(Err(error))) => { self.status = format!("Launch failed: {error}"); self.launch_rx = None; }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.status = "Launch task stopped unexpectedly.".into();
                self.launch_rx = None;
            }
            _ => {}
        }
        let versions_result = self.versions_rx.as_ref().map(|rx| rx.try_recv());
        match versions_result {
            Some(Ok(Ok(versions))) => {
                if self.selected_version_id.is_empty() {
                    self.selected_version_id = versions.iter().find(|v| v.is_release())
                        .map(|v| v.id.clone()).unwrap_or_default();
                }
                self.available_versions = versions;
                self.versions_rx = None;
                self.status = "Minecraft version manifest loaded.".into();
            }
            Some(Ok(Err(error))) => { self.status = format!("Could not load versions: {error}"); self.versions_rx = None; }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.status = "Version list task stopped unexpectedly.".into();
                self.versions_rx = None;
            }
            _ => {}
        }
        if let Some(rx) = &self.download_progress_rx {
            for message in rx.try_iter() { self.download_progress = message; }
        }
        let download_result = self.download_rx.as_ref().map(|rx| rx.try_recv());
        match download_result {
            Some(Ok(Ok(done))) => {
                if let Some(version) = done.minecraft_version {
                    if let Ok(profile) = self.state.installations.get_mut(&done.profile_id) {
                        profile.version_id = version;
                    }
                }
                if let Some((loader, loader_version)) = done.loader {
                    if let Ok(profile) = self.state.installations.get_mut(&done.profile_id) {
                        profile.loader = loader;
                        profile.loader_version = Some(loader_version);
                    }
                }
                let _ = self.state.installations.save(&self.state.layout);
                self.status = done.message;
                self.download_rx = None;
            }
            Some(Ok(Err(error))) => { self.status = format!("Download failed: {error}"); self.download_rx = None; }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.status = "Download task stopped unexpectedly.".into();
                self.download_rx = None;
            }
            _ => {}
        }
        let modrinth_result = self.modrinth_rx.as_ref().map(|rx| rx.try_recv());
        match modrinth_result {
            Some(Ok(Ok(results))) => {
                self.status = format!("Modrinth: {} projects found.", results.len());
                self.modrinth_results = results;
                self.modrinth_rx = None;
            }
            Some(Ok(Err(error))) => {
                self.status = format!("Modrinth search failed: {error}");
                self.modrinth_rx = None;
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.status = "Modrinth search stopped unexpectedly.".into();
                self.modrinth_rx = None;
            }
            _ => {}
        }
        let auth_messages: Vec<AuthMessage> = self.auth_rx.as_ref()
            .map(|rx| rx.try_iter().collect()).unwrap_or_default();
        for message in auth_messages {
            match message {
                AuthMessage::Event(event) => match event {
                    AuthEvent::ShowCode { verification_uri, user_code } => {
                        self.auth_url = verification_uri;
                        self.auth_code = user_code;
                        self.status = "Microsoft sign-in: open the verification page and enter the displayed code.".into();
                    }
                    AuthEvent::Waiting => self.status = "Waiting for Microsoft sign-in...".into(),
                    AuthEvent::Exchanging => self.status = "Connecting Microsoft, Xbox and Minecraft services...".into(),
                    AuthEvent::Verifying => self.status = "Checking Minecraft Java ownership...".into(),
                    AuthEvent::Done => self.status = "Microsoft sign-in completed.".into(),
                    AuthEvent::Error(error) => self.status = format!("Microsoft sign-in: {error}"),
                },
                AuthMessage::Finished(result) => {
                    self.auth_rx = None;
                    match result {
                        Ok(account) => {
                            self.state.accounts.add(Account::Microsoft(account));
                            match self.state.accounts.save(&self.state.layout) {
                                Ok(()) => self.status = "Microsoft account saved securely.".into(),
                                Err(e) => self.status = format!("Account authenticated but could not be saved: {e}"),
                            }
                            self.auth_code.clear();
                            self.auth_url.clear();
                        }
                        Err(error) => self.status = format!("Microsoft sign-in failed: {error}"),
                    }
                }
            }
        }
        Self::apply_theme(ctx);

        egui::SidePanel::left("sidebar")
            .resizable(false)
            .default_width(210.0)
            .show(ctx, |ui| {
                ui.add_space(10.0);
                ui.heading("SD LAUNCHER");
                ui.small("SD GAMING");
                ui.separator();
                for p in Page::ALL {
                    let selected = self.page == p;
                    if ui.selectable_label(selected, p.label()).clicked() {
                        self.page = p;
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.small(&self.status);
                    ui.separator();
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| match self.page {
            Page::Home => {
                ui.heading("Dashboard");
                ui.label(format!(
                    "RAM: {} MB installed · {} MB available · {} MB recommended",
                    self.mem.total_mb, self.mem.available_mb, self.mem.recommended_mb
                ));
                ui.label(format!(
                    "Hardware Tier: {} ({}, {} cores)",
                    self.recommendation.tier, self.hardware.cpu_name, self.hardware.cpu_cores
                ));
                ui.add_space(16.0);
                let can_launch = self.state.installations.selected().is_some()
                    && self.state.accounts.selected().is_some()
                    && self.launch_rx.is_none();
                if ui.add_enabled(can_launch, egui::Button::new("PLAY")).clicked() {
                    let profile = self.state.installations.selected().cloned();
                    let account = self.state.accounts.selected().cloned();
                    if let (Some(profile), Some(account)) = (profile, account) {
                        if let Err(error) = ram::validate_ram(profile.ram_mb as u64, &self.mem) {
                            self.status = format!("Unsafe RAM setting: {error}");
                        } else {
                            let layout = self.state.layout.clone();
                            let (tx, rx) = mpsc::channel();
                            let (progress_tx, progress_rx) = mpsc::channel::<String>();
                            self.download_progress_rx = Some(progress_rx);
                            let (console_tx, console_rx) = mpsc::channel::<(bool, String)>();
                            self.console_rx = Some(console_rx);
                            self.download_progress = "Preparing Minecraft files...".into();
                            self.launch_rx = Some(rx);
                            self.status = "Preparing Minecraft: checking Java and downloading required files...".into();
                            std::thread::spawn(move || {
                                let result = (|| -> Result<String, String> {
                                    let runtime = tokio::runtime::Builder::new_multi_thread()
                                        .enable_all().build().map_err(|e| e.to_string())?;
                                    runtime.block_on(async move {
                                        let manifest = sd_launcher_core::minecraft::manifest::fetch_manifest()
                                            .await.map_err(|e| e.to_string())?;
                                        let wanted = if profile.version_id == "latest-release" {
                                            manifest.latest.release.clone()
                                        } else if profile.version_id == "latest-snapshot" {
                                            manifest.latest.snapshot.clone()
                                        } else {
                                            profile.version_id.clone()
                                        };
                                        let version_ref = manifest.versions.iter()
                                            .find(|v| v.id == wanted)
                                            .ok_or_else(|| format!("Minecraft version '{wanted}' was not found in Mojang's manifest"))?;
                                        let base_version = sd_launcher_core::minecraft::manifest::fetch_version_json(&version_ref.url)
                                            .await.map_err(|e| e.to_string())?;
                                        let runtimes = sd_launcher_core::java::detect_java_runtimes();
                                        let java = sd_launcher_core::java::select_best_runtime(&runtimes, base_version.required_java_major())
                                            .ok_or_else(|| format!("Java {} or newer was not found. Install a compatible 64-bit Java runtime and try again.", base_version.required_java_major()))?;
                                        let version = match profile.loader {
                                            sd_launcher_core::profiles::ModLoader::Vanilla => base_version.clone(),
                                            sd_launcher_core::profiles::ModLoader::Fabric => {
                                                let loader_id = sd_launcher_core::loaders::install_fabric_client(
                                                    &wanted, profile.loader_version.as_deref(), &java.executable, &layout
                                                ).await.map_err(|e| e.to_string())?;
                                                let json_path = layout.versions.join(&loader_id).join(format!("{loader_id}.json"));
                                                let json = std::fs::read_to_string(&json_path)
                                                    .map_err(|e| format!("Fabric profile JSON was not created: {e}"))?;
                                                let mut child = sd_launcher_core::minecraft::manifest::parse_version_json(&json)
                                                    .map_err(|e| e.to_string())?;
                                                sd_launcher_core::minecraft::manifest::merge_inherits(&mut child, &base_version);
                                                child
                                            }
                                            sd_launcher_core::profiles::ModLoader::Quilt => {
                                                let loader_id = sd_launcher_core::loaders::install_quilt_client(
                                                    &wanted, profile.loader_version.as_deref(), &java.executable, &layout
                                                ).await.map_err(|e| e.to_string())?;
                                                let json_path = layout.versions.join(&loader_id).join(format!("{loader_id}.json"));
                                                let json = std::fs::read_to_string(&json_path)
                                                    .map_err(|e| format!("Quilt profile JSON was not created: {e}"))?;
                                                let mut child = sd_launcher_core::minecraft::manifest::parse_version_json(&json)
                                                    .map_err(|e| e.to_string())?;
                                                sd_launcher_core::minecraft::manifest::merge_inherits(&mut child, &base_version);
                                                child
                                            }
                                            sd_launcher_core::profiles::ModLoader::Forge => {
                                                let loader_id = sd_launcher_core::loaders::install_forge_client(
                                                    &wanted, profile.loader_version.as_deref(), &java.executable, &layout
                                                ).await.map_err(|e| e.to_string())?;
                                                let json_path = layout.versions.join(&loader_id).join(format!("{loader_id}.json"));
                                                let json = std::fs::read_to_string(&json_path)
                                                    .map_err(|e| format!("Forge profile JSON was not created: {e}"))?;
                                                let mut child = sd_launcher_core::minecraft::manifest::parse_version_json(&json)
                                                    .map_err(|e| e.to_string())?;
                                                sd_launcher_core::minecraft::manifest::merge_inherits(&mut child, &base_version);
                                                child
                                            }
                                            sd_launcher_core::profiles::ModLoader::NeoForge => {
                                                let loader_id = sd_launcher_core::loaders::install_neoforge_client(
                                                    &wanted, profile.loader_version.as_deref(), &java.executable, &layout
                                                ).await.map_err(|e| e.to_string())?;
                                                let json_path = layout.versions.join(&loader_id).join(format!("{loader_id}.json"));
                                                let json = std::fs::read_to_string(&json_path)
                                                    .map_err(|e| format!("NeoForge profile JSON was not created: {e}"))?;
                                                let mut child = sd_launcher_core::minecraft::manifest::parse_version_json(&json)
                                                    .map_err(|e| e.to_string())?;
                                                sd_launcher_core::minecraft::manifest::merge_inherits(&mut child, &base_version);
                                                child
                                            }
                                        };
                                        let progress_sender = progress_tx.clone();
                                        let callback: sd_launcher_core::error::ProgressCallback =
                                            std::sync::Arc::new(move |p| {
                                                let percent = p.percent().map(|v| format!("{v}%")).unwrap_or_else(|| "…".into());
                                                let speed = (p.bytes_per_sec / 1024.0).max(0.0);
                                                let _ = progress_sender.send(format!("{} — {} — {:.0} KB/s", p.label, percent, speed));
                                            });
                                        let install = sd_launcher_core::minecraft::version::install_version(
                                            &version, &layout, &sd_launcher_core::minecraft::libraries::RuleContext::windows(),
                                            Some(callback), None
                                        ).await.map_err(|e| e.to_string())?;
                                        let plan = sd_launcher_core::minecraft::launch::build_launch_plan(
                                            &sd_launcher_core::minecraft::launch::LaunchRequest {
                                                installation: &profile,
                                                version: &version,
                                                account: &account,
                                                java: &java,
                                                layout: &layout,
                                                natives_dir: install.natives_dir,
                                                classpath: install.classpath,
                                                resolution: None,
                                                target_os: "windows",
                                            }
                                        ).map_err(|e| e.to_string())?;
                                        std::fs::create_dir_all(&plan.working_directory)
                                            .map_err(|e| format!("Could not create game directory: {e}"))?;
                                        let mut command = std::process::Command::new(&plan.java_executable);
                                        command.args(&plan.jvm_args)
                                            .arg(&plan.main_class)
                                            .args(&plan.game_args)
                                            .current_dir(&plan.working_directory)
                                            .stdout(std::process::Stdio::piped())
                                            .stderr(std::process::Stdio::piped());
                                        #[cfg(windows)]
                                        {
                                            use std::os::windows::process::CommandExt;
                                            command.creation_flags(0x08000000);
                                        }
                                        let mut child = command.spawn().map_err(|e| format!("Could not start Java: {e}"))?;
                                        if let Some(stdout) = child.stdout.take() {
                                            let log_tx = console_tx.clone();
                                            std::thread::spawn(move || {
                                                for line in std::io::BufReader::new(stdout).lines().flatten() {
                                                    let _ = log_tx.send((false, line));
                                                }
                                            });
                                        }
                                        if let Some(stderr) = child.stderr.take() {
                                            let log_tx = console_tx.clone();
                                            std::thread::spawn(move || {
                                                for line in std::io::BufReader::new(stderr).lines().flatten() {
                                                    let _ = log_tx.send((true, line));
                                                }
                                            });
                                        }
                                        let _ = console_tx.send((false, format!("Minecraft {} process started.", plan.version_id)));
                                        Ok(format!("Minecraft {} started successfully.", plan.version_id))
                                    })
                                })();
                                let _ = tx.send(result);
                            });
                        }
                    }
                }
                if self.state.accounts.selected().is_none() {
                    ui.label("Select or create an account in Accounts before playing.");
                }
                if self.state.installations.selected().is_none() {
                    ui.label("Create or select an installation profile first.");
                }
            }
            Page::Versions => {
                ui.heading("Installed Minecraft Versions");
                ui.label("Choose an official Minecraft Java version. The launcher downloads missing files automatically when you press PLAY.");
                ui.horizontal(|ui| {
                    if ui.add_enabled(self.versions_rx.is_none(), egui::Button::new("Refresh official version list")).clicked() {
                        let (tx, rx) = mpsc::channel();
                        self.versions_rx = Some(rx);
                        self.status = "Loading Mojang version manifest...".into();
                        std::thread::spawn(move || {
                            let result = (|| -> Result<Vec<sd_launcher_core::minecraft::manifest::VersionRef>, String> {
                                let runtime = tokio::runtime::Builder::new_multi_thread().enable_all()
                                    .build().map_err(|e| e.to_string())?;
                                runtime.block_on(async {
                                    let manifest = sd_launcher_core::minecraft::manifest::fetch_manifest()
                                        .await.map_err(|e| e.to_string())?;
                                    Ok(manifest.versions)
                                })
                            })();
                            let _ = tx.send(result);
                        });
                    }
                    egui::ComboBox::from_id_source("minecraft_version_select")
                        .selected_text(if self.selected_version_id.is_empty() { "Select version" } else { &self.selected_version_id })
                        .show_ui(ui, |ui| {
                            for version in self.available_versions.iter().take(100) {
                                ui.selectable_value(&mut self.selected_version_id, version.id.clone(),
                                    format!("{} ({})", version.id, version.kind));
                            }
                        });
                    if ui.button("Apply to selected profile").clicked() {
                        if let Some(id) = self.state.installations.selected.clone() {
                            if let Ok(profile) = self.state.installations.get_mut(&id) {
                                profile.version_id = self.selected_version_id.clone();
                                let _ = self.state.installations.save(&self.state.layout);
                                self.status = format!("Profile version set to {}. Press PLAY to install and launch.", self.selected_version_id);
                            }
                        } else {
                            self.status = "Create or select an installation profile first.".into();
                        }
                    }
                });
                ui.separator();
                ui.label("Installed versions in the SD Launcher game directory:");
                let versions_dir = self.state.layout.versions.clone();
                if let Ok(entries) = std::fs::read_dir(&versions_dir) {
                    let mut found = Vec::new();
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_dir() {
                            let id = entry.file_name().to_string_lossy().to_string();
                            let jar = path.join(format!("{id}.jar"));
                            if jar.is_file() { found.push(id); }
                        }
                    }
                    found.sort();
                    if found.is_empty() { ui.label("No versions are installed in this launcher yet. Choose an official version above, apply it to a profile, then press PLAY to download and install it."); }
                    for id in found { ui.horizontal(|ui| { ui.label("Minecraft"); ui.monospace(id); }); }
                } else { ui.label("Could not read versions directory."); }
                ui.small(format!("Game data: {}", versions_dir.display()));
            }
            Page::Installations => {
                ui.heading("Installations / Profiles");
                ui.label("Choose a profile and adjust its Java heap allocation.");
                let profiles: Vec<(String, String, String, u32, sd_launcher_core::profiles::ModLoader)> = self.state.installations.installations.iter()
                    .map(|p| (p.id.clone(), p.name.clone(), p.version_id.clone(), p.ram_mb, p.loader)).collect();
                for (id, name, version, ram_mb, loader) in profiles {
                    let selected = self.state.installations.selected.as_deref() == Some(id.as_str());
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            if ui.selectable_label(selected, &name).clicked() {
                                let _ = self.state.installations.set_selected(&id);
                                let _ = self.state.installations.save(&self.state.layout);
                            }
                            ui.label(format!("Minecraft: {version}"));
                            if ui.small_button("Delete").clicked() {
                                let _ = self.state.installations.remove(&id);
                                let _ = self.state.installations.save(&self.state.layout);
                                self.status = format!("Profile '{}' deleted.", name);
                            }
                        });
                        ui.label(format!("Allocated RAM: {ram_mb} MB"));
                        ui.label(format!("Loader: {}", loader));
                        if selected {
                            let mut chosen_loader = loader;
                            egui::ComboBox::from_id_source("profile_loader")
                                .selected_text(chosen_loader.to_string())
                                .show_ui(ui, |ui| {
                                    for item in sd_launcher_core::profiles::ModLoader::all() {
                                        ui.selectable_value(&mut chosen_loader, *item, item.to_string());
                                    }
                                });
                            if chosen_loader != loader {
                                if let Ok(profile) = self.state.installations.get_mut(&id) {
                                    profile.loader = chosen_loader;
                                    profile.loader_version = None;
                                }
                                let _ = self.state.installations.save(&self.state.layout);
                                self.status = format!("Loader changed to {}. Loader setup is not installed yet.", chosen_loader);
                            }
                            let mut value = ram_mb as i32;
                            let safe_max = self.mem.max_safe_mb.min(4096).max(512) as i32;
                            if ui.add(egui::Slider::new(&mut value, 512..=safe_max).text("RAM (MB)")).changed() {
                                if let Ok(profile) = self.state.installations.get_mut(&id) {
                                    profile.ram_mb = value as u32;
                                    let _ = self.state.installations.save(&self.state.layout);
                                    self.status = format!("RAM set to {} MB", value);
                                }
                            }
                        }
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.profile_name).hint_text("New profile name").desired_width(220.0));
                    if ui.button("Create profile").clicked() {
                        let name = if self.profile_name.trim().is_empty() { "New Installation" } else { self.profile_name.trim() };
                        let profile = sd_launcher_core::profiles::Installation {
                            id: String::new(),
                            name: name.to_string(),
                            version_id: "latest-release".into(),
                            loader: sd_launcher_core::profiles::ModLoader::Vanilla,
                            loader_version: None,
                            java_id: None,
                            ram_mb: self.recommendation.ram_mb.min(u32::MAX as u64) as u32,
                            game_dir: None,
                            jvm_args: Vec::new(),
                            game_args: Vec::new(),
                            last_played: None,
                            created: chrono::Utc::now(),
                            icon: Some("🎮".into()),
                        };
                        self.state.installations.add(profile);
                        let _ = self.state.installations.save(&self.state.layout);
                        self.profile_name.clear();
                        self.status = "New installation profile created.".into();
                    }
                });
                if ui.button("Create default profile if missing").clicked() {
                    self.state.installations.ensure_default(self.recommendation.ram_mb.min(u32::MAX as u64) as u32);
                    let _ = self.state.installations.save(&self.state.layout);
                    self.status = "Profile list refreshed.".into();
                }
            }
            Page::Accounts => {
                ui.heading("Accounts");
                ui.label("Microsoft account (official device-code sign-in):");
                if ui.add_enabled(self.auth_rx.is_none(), egui::Button::new("Sign in with Microsoft")).clicked() {
                    let (tx, rx) = mpsc::channel();
                    self.auth_rx = Some(rx);
                    self.auth_code.clear();
                    self.auth_url.clear();
                    self.status = "Requesting Microsoft sign-in code...".into();
                    std::thread::spawn(move || {
                        let result = (|| -> Result<MicrosoftAccount, String> {
                            let runtime = tokio::runtime::Builder::new_multi_thread()
                                .enable_all().build().map_err(|e| e.to_string())?;
                            let event_tx = tx.clone();
                            let listener = move |event: AuthEvent| { let _ = event_tx.send(AuthMessage::Event(event)); };
                            runtime.block_on(sd_launcher_core::accounts::microsoft::authenticate(
                                sd_launcher_core::accounts::microsoft::DEFAULT_CLIENT_ID,
                                sd_launcher_core::accounts::microsoft::SCOPE,
                                Some(&listener),
                                600
                            )).map_err(|e| e.to_string())
                        })();
                        let _ = tx.send(AuthMessage::Finished(result));
                    });
                }
                if !self.auth_url.is_empty() {
                    ui.label("Open this page in your browser:");
                    ui.hyperlink(&self.auth_url);
                    ui.label("Enter this code:");
                    ui.monospace(&self.auth_code);
                }
                ui.separator();
                ui.label("Create an Offline account (offline play only; online services require Microsoft login):");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut self.offline_name);
                    if ui.button("Create Offline").clicked() {
                        match sd_launcher_core::accounts::offline::create(&self.offline_name) {
                            Ok(acc) => {
                                self.state.accounts.add(Account::Offline(acc));
                                let _ = self.state.accounts.save(&self.state.layout);
                                self.offline_name.clear();
                                self.status = "Offline account created.".into();
                            }
                            Err(e) => self.status = e.to_string(),
                        }
                    }
                });
                ui.separator();
                let accounts: Vec<(String, String, bool)> = self.state.accounts.all().iter()
                    .map(|a| (a.id().to_string(), a.username().to_string(), a.is_offline())).collect();
                for (id, username, offline) in accounts {
                    let selected = self.state.accounts.selected.as_deref() == Some(id.as_str());
                    ui.horizontal(|ui| {
                        if ui.selectable_label(selected, format!("{} ({})", username, if offline { "Offline" } else { "Microsoft" })).clicked() {
                            let _ = self.state.accounts.set_selected(&id);
                            let _ = self.state.accounts.save(&self.state.layout);
                            self.status = format!("Selected account: {username}");
                        }
                        if selected { ui.label("✓ Active"); }
                        if ui.small_button("Remove").clicked() {
                            let _ = self.state.accounts.remove(&id);
                            let _ = self.state.accounts.save(&self.state.layout);
                            self.status = format!("Account '{}' removed from this launcher.", username);
                        }
                    });
                }
            }
            Page::Console => {
                ui.heading("Live Console");
                ui.horizontal(|ui| {
                    ui.label("Filter:");
                    ui.text_edit_singleline(&mut self.console_filter);
                    if ui.button("Clear").clicked() {
                        self.state.console.clear();
                    }
                });
                ui.separator();
                if ui.button("Export console log").clicked() {
                    let path = self.state.layout.logs.join("sd-launcher-console.txt");
                    match std::fs::write(&path, self.state.console.export_text()) {
                        Ok(()) => self.status = format!("Console exported to {}", path.display()),
                        Err(e) => self.status = format!("Console export failed: {e}"),
                    }
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for entry in self.state.console.entries() {
                        if !self.console_filter.is_empty()
                            && !entry.message.to_lowercase().contains(&self.console_filter.to_lowercase())
                        {
                            continue;
                        }
                        ui.monospace(format!(
                            "[{}] {:?}: {}",
                            entry.timestamp.format("%H:%M:%S"),
                            entry.level,
                            entry.message
                        ));
                    }
                });
            }
            Page::Settings => {
                ui.heading("Settings & Optimizer");
                if ui.button("Scan My PC").clicked() {
                    self.hardware = optimizer::scan_hardware();
                    self.recommendation = optimizer::recommend(&self.hardware);
                    self.mem = ram::detect_memory();
                    self.status = format!("Detected {} profile.", self.recommendation.tier);
                }
                ui.label(format!("Recommended RAM: {} MB", self.recommendation.ram_mb));
                ui.label(format!("Render distance: {}", self.recommendation.render_distance));
                ui.label(format!("Simulation distance: {}", self.recommendation.simulation_distance));
                ui.label(format!("Graphics: {}", self.recommendation.graphics));
                ui.separator();
                ui.label(format!("CPU: {} ({} cores / {} threads)", self.hardware.cpu_name, self.hardware.cpu_cores, self.hardware.cpu_threads));
                ui.label(format!("GPU: {}", self.hardware.gpu_name));
                ui.label(format!("RAM: {} MB total, {} MB available", self.hardware.total_ram_mb, self.hardware.available_ram_mb));
                ui.label(format!("OS: {} {}", self.hardware.os_name, self.hardware.os_version));
                ui.separator();
                ui.heading("Java Runtime Manager");
                if ui.button("Refresh Java detection").clicked() {
                    self.java_runtimes = sd_launcher_core::java::detect_java_runtimes();
                    self.status = format!("Detected {} Java runtime(s).", self.java_runtimes.len());
                }
                if self.java_runtimes.is_empty() {
                    ui.label("No Java runtime detected. Install a compatible 64-bit Java version to play Minecraft.");
                } else {
                    for runtime in &self.java_runtimes {
                        ui.group(|ui| {
                            ui.label(format!("{} — {} — {}", runtime.name, runtime.arch, runtime.source));
                            ui.small(runtime.executable.display().to_string());
                        });
                    }
                }
                ui.separator();
                ui.label("Optimization notes:");
                for note in &self.recommendation.performance_notes { ui.label(format!("• {note}")); }
                ui.separator();
                ui.heading("Launcher preferences");
                let mut auto_optimize = self.state.config.auto_optimize;
                if ui.checkbox(&mut auto_optimize, "Auto-detect and recommend settings").changed() {
                    self.state.config.auto_optimize = auto_optimize;
                    let _ = self.state.config.save(&self.state.layout);
                }
                let mut check_updates = self.state.config.check_updates;
                if ui.checkbox(&mut check_updates, "Check for launcher updates").changed() {
                    self.state.config.check_updates = check_updates;
                    let _ = self.state.config.save(&self.state.layout);
                }
                let mut console_visible = self.state.config.console_visible;
                if ui.checkbox(&mut console_visible, "Show console by default").changed() {
                    self.state.config.console_visible = console_visible;
                    let _ = self.state.config.save(&self.state.layout);
                }
                let mut concurrency = self.state.config.download_concurrency as i32;
                if ui.add(egui::Slider::new(&mut concurrency, 1..=8).text("Download concurrency")).changed() {
                    self.state.config.download_concurrency = concurrency as usize;
                    let _ = self.state.config.save(&self.state.layout);
                }
                if ui.button("Apply recommended RAM to selected profile").clicked() {
                    if let Some(id) = self.state.installations.selected.clone() {
                        let applied = self.recommendation.ram_mb.min(u32::MAX as u64) as u32;
                        if let Ok(profile) = self.state.installations.get_mut(&id) {
                            profile.ram_mb = applied;
                        }
                        let _ = self.state.installations.save(&self.state.layout);
                        self.status = format!("Recommended RAM {} MB applied.", applied);
                    } else { self.status = "Select an installation profile first.".into(); }
                }
            }
            Page::Skins => {
                ui.heading("Skin Manager");
                ui.label("Import PNG skins for your collection. Applying a skin to a Microsoft account requires the official account skin service.");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.skin_name).hint_text("Skin name").desired_width(160.0));
                    ui.add(egui::TextEdit::singleline(&mut self.import_path).hint_text("Full path to skin PNG").desired_width(360.0));
                    egui::ComboBox::from_id_source("skin_model").selected_text(&self.skin_model).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.skin_model, "classic".into(), "Classic");
                        ui.selectable_value(&mut self.skin_model, "slim".into(), "Slim");
                    });
                    if ui.button("Import PNG").clicked() {
                        let name = if self.skin_name.trim().is_empty() { "My Skin" } else { self.skin_name.trim() };
                        let source = std::path::PathBuf::from(self.import_path.trim());
                        let model = if self.skin_model == "slim" { sd_launcher_core::skins::SkinModel::Slim }
                            else { sd_launcher_core::skins::SkinModel::Classic };
                        match sd_launcher_core::skins::import_skin(&source, &self.state.layout.skins, name, model) {
                            Ok(skin) => {
                                self.status = format!("Skin '{}' imported.", skin.name);
                                self.skin_name.clear();
                                self.import_path.clear();
                            }
                            Err(e) => self.status = format!("Skin import failed: {e}"),
                        }
                    }
                });
                if ui.add_enabled(self.skin_rx.is_none(), egui::Button::new("Upload this PNG to selected Microsoft account")).clicked() {
                    let source = std::path::PathBuf::from(self.import_path.trim());
                    let account = self.state.accounts.selected().cloned();
                    match (account, std::fs::read(&source)) {
                        (Some(Account::Microsoft(account)), Ok(bytes)) => {
                            let variant = self.skin_model.clone();
                            let (tx, rx) = mpsc::channel();
                            self.skin_rx = Some(rx);
                            self.status = "Uploading skin to Minecraft account...".into();
                            std::thread::spawn(move || {
                                let result = (|| -> Result<String, String> {
                                    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all()
                                        .build().map_err(|e| e.to_string())?;
                                    runtime.block_on(sd_launcher_core::accounts::microsoft::change_skin(&account, bytes, &variant))
                                        .map_err(|e| e.to_string())?;
                                    Ok("Minecraft skin uploaded successfully.".into())
                                })();
                                let _ = tx.send(result);
                            });
                        }
                        (Some(Account::Offline(_)), _) => self.status = "Skin upload requires a Microsoft account.".into(),
                        (None, _) => self.status = "Select a Microsoft account first.".into(),
                        (_, Err(e)) => self.status = format!("Could not read PNG file: {e}"),
                    }
                }
                ui.separator();
                ui.label("Saved skins — select a skin to see its 3D preview:");
                let mut saved_skins: Vec<std::path::PathBuf> = std::fs::read_dir(&self.state.layout.skins)
                    .into_iter().flatten().flatten().map(|entry| entry.path())
                    .filter(|path| path.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("png")).unwrap_or(false))
                    .collect();
                saved_skins.sort();
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        for path in &saved_skins {
                            let name = path.file_name().unwrap_or_default().to_string_lossy();
                            let selected = self.selected_skin_preview.as_ref() == Some(path);
                            if ui.selectable_label(selected, name.as_ref()).clicked() {
                                self.selected_skin_preview = Some(path.clone());
                            }
                        }
                        if ui.button("Open skins folder").clicked() {
                            #[cfg(windows)]
                            { let _ = std::process::Command::new("explorer").arg(&self.state.layout.skins).spawn(); }
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.strong("3D Skin Preview");
                        if let Some(path) = self.selected_skin_preview.clone() {
                            match image::open(&path) {
                                Ok(image) => {
                                    let rgba = image.to_rgba8();
                                    if rgba.width() >= 64 && rgba.height() >= 64 {
                                        let pixel = |x: u32, y: u32| {
                                            let p = rgba.get_pixel(x.min(rgba.width()-1), y.min(rgba.height()-1));
                                            egui::Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3])
                                        };
                                        let head = pixel(8, 8);
                                        let body = pixel(20, 20);
                                        let arm = pixel(44, 20);
                                        let leg = pixel(4, 20);
                                        let (rect, _) = ui.allocate_exact_size(egui::vec2(260.0, 300.0), egui::Sense::hover());
                                        let painter = ui.painter_at(rect);
                                        let cx = rect.center().x;
                                        let top = rect.top() + 18.0;
                                        let cube = |p: &egui::Painter, x: f32, y: f32, w: f32, h: f32, d: f32, c: egui::Color32| {
                                            let shade = |k: f32| egui::Color32::from_rgb((c.r() as f32*k) as u8,(c.g() as f32*k) as u8,(c.b() as f32*k) as u8);
                                            let front = vec![egui::pos2(x-w/2.0,y),egui::pos2(x+w/2.0,y),egui::pos2(x+w/2.0,y+h),egui::pos2(x-w/2.0,y+h)];
                                            let side = vec![egui::pos2(x+w/2.0,y),egui::pos2(x+w/2.0-d,y-d/2.0),egui::pos2(x+w/2.0-d,y+h-d/2.0),egui::pos2(x+w/2.0,y+h)];
                                            let topf = vec![egui::pos2(x-w/2.0,y),egui::pos2(x+w/2.0,y),egui::pos2(x+w/2.0-d,y-d/2.0),egui::pos2(x-w/2.0-d,y-d/2.0)];
                                            p.add(egui::Shape::convex_polygon(topf,shade(1.15),egui::Stroke::new(1.0,egui::Color32::BLACK)));
                                            p.add(egui::Shape::convex_polygon(side,shade(0.65),egui::Stroke::new(1.0,egui::Color32::BLACK)));
                                            p.add(egui::Shape::convex_polygon(front,c,egui::Stroke::new(1.0,egui::Color32::BLACK)));
                                        };
                                        cube(&painter,cx,top+5.0,48.0,48.0,10.0,head);
                                        cube(&painter,cx,top+58.0,42.0,68.0,9.0,body);
                                        cube(&painter,cx-34.0,top+59.0,16.0,65.0,5.0,arm);
                                        cube(&painter,cx+34.0,top+59.0,16.0,65.0,5.0,arm);
                                        cube(&painter,cx-12.0,top+132.0,18.0,75.0,5.0,leg);
                                        cube(&painter,cx+12.0,top+132.0,18.0,75.0,5.0,leg);
                                        ui.small(format!("{} × {} PNG",rgba.width(),rgba.height()));
                                    } else { ui.colored_label(egui::Color32::YELLOW,"Skin PNG must be at least 64 × 64."); }
                                }
                                Err(error) => { ui.colored_label(egui::Color32::RED,format!("Preview failed: {error}")); }
                            }
                        } else {
                            ui.label("Import a skin, then select it here.");
                        }
                    });
                });
            }
            Page::Modrinth => {
                ui.heading("Modrinth Project Browser");
                ui.label("Search mods, modpacks, resource packs and shaders from Modrinth.");
                ui.horizontal(|ui| {
                    ui.label("Type:");
                    egui::ComboBox::from_id_source("modrinth_type")
                        .selected_text(&self.modrinth_type)
                        .show_ui(ui, |ui| {
                            for kind in ["Mod", "Modpack", "ResourcePack", "Shader"] {
                                ui.selectable_value(&mut self.modrinth_type, kind.into(), kind);
                            }
                        });
                    ui.add(egui::TextEdit::singleline(&mut self.modrinth_query)
                        .hint_text("Search Modrinth...").desired_width(300.0));
                    if ui.add_enabled(self.modrinth_rx.is_none() && !self.modrinth_query.trim().is_empty(),
                        egui::Button::new("Search")).clicked() {
                        let query = self.modrinth_query.trim().to_string();
                        let kind = match self.modrinth_type.as_str() {
                            "Modpack" => sd_launcher_core::modrinth::ProjectType::Modpack,
                            "ResourcePack" => sd_launcher_core::modrinth::ProjectType::ResourcePack,
                            "Shader" => sd_launcher_core::modrinth::ProjectType::Shader,
                            _ => sd_launcher_core::modrinth::ProjectType::Mod,
                        };
                        let (tx, rx) = mpsc::channel();
                        self.modrinth_rx = Some(rx);
                        self.status = "Searching Modrinth...".into();
                        std::thread::spawn(move || {
                            let result = (|| -> Result<Vec<sd_launcher_core::modrinth::SearchHit>, String> {
                                let runtime = tokio::runtime::Builder::new_multi_thread()
                                    .enable_all().build().map_err(|e| e.to_string())?;
                                runtime.block_on(async move {
                                    let client = sd_launcher_core::modrinth::ModrinthClient::new();
                                    let response = client.search(&query, kind, None, None, 20)
                                        .await.map_err(|e| e.to_string())?;
                                    Ok(response.hits)
                                })
                            })();
                            let _ = tx.send(result);
                        });
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for hit in self.modrinth_results.clone() {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.strong(&hit.title);
                                ui.label(format!("by {}", hit.author));
                                ui.hyperlink_to("Open on Modrinth", format!("https://modrinth.com/{}/{}",
                                    hit.project_type, hit.slug));
                            });
                            ui.label(&hit.description);
                            ui.small(format!("Downloads: {}", hit.downloads));
                            let installable = ["mod", "resourcepack", "shader", "modpack"].contains(&hit.project_type.as_str());
                            if ui.add_enabled(installable && self.download_rx.is_none(),
                                egui::Button::new("Install latest file")).clicked() {
                                if let Some(profile) = self.state.installations.selected().cloned() {
                                    let layout = self.state.layout.clone();
                                    let (tx, rx) = mpsc::channel();
                                    self.download_rx = Some(rx);
                                    let (progress_tx, progress_rx) = mpsc::channel::<String>();
                                    self.download_progress_rx = Some(progress_rx);
                                    self.download_progress = "Queued".into();
                                    let cancel_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                                    self.download_cancel = Some(cancel_flag.clone());
                                    self.status = format!("Preparing download: {}...", hit.title);
                                    std::thread::spawn(move || {
                                        let result = (|| -> Result<DownloadFinished, String> {
                                            let runtime = tokio::runtime::Builder::new_multi_thread()
                                                .enable_all().build().map_err(|e| e.to_string())?;
                                            runtime.block_on(async move {
                                                let client = sd_launcher_core::modrinth::ModrinthClient::new();
                                                let versions = client.project_versions(&hit.project_id)
                                                    .await.map_err(|e| e.to_string())?;
                                                let version = versions.first()
                                                    .ok_or_else(|| "No downloadable version was found.".to_string())?;
                                                let file = version.files.iter().find(|f| f.primary)
                                                    .or_else(|| version.files.first())
                                                    .ok_or_else(|| "This project version has no downloadable file.".to_string())?;
                                                let progress_sender = progress_tx.clone();
                                                let callback: sd_launcher_core::error::ProgressCallback =
                                                    std::sync::Arc::new(move |p| {
                                                        let percent = p.percent().map(|v| format!("{v}%")).unwrap_or_else(|| "…".into());
                                                        let speed = (p.bytes_per_sec / 1024.0).max(0.0);
                                                        let _ = progress_sender.send(format!("{} — {} — {:.0} KB/s", p.label, percent, speed));
                                                    });
                                                let profile_id = profile.id.clone();
                                                if hit.project_type == "modpack" {
                                                    let pack_path = layout.cache.join(&file.filename);
                                                    let task = sd_launcher_core::download::DownloadTask::new(
                                                        file.url.clone(), &pack_path, format!("Modrinth modpack: {}", hit.title)
                                                    ).with_sha1(file.hashes.sha1.clone());
                                                    sd_launcher_core::download::download_file(
                                                        &task, Some(callback.clone()), Some(cancel_flag.clone()), true
                                                    ).await.map_err(|e| e.to_string())?;
                                                    let pack = sd_launcher_core::modrinth_pack::install_mrpack(
                                                        &pack_path, &profile.game_directory(&layout),
                                                        Some(callback), Some(cancel_flag)
                                                    ).await.map_err(|e| e.to_string())?;
                                                    let minecraft_version = pack.dependencies.get("minecraft").cloned();
                                                    let loader = if let Some(v) = pack.dependencies.get("fabric-loader") {
                                                        Some((sd_launcher_core::profiles::ModLoader::Fabric, v.clone()))
                                                    } else if let Some(v) = pack.dependencies.get("quilt-loader") {
                                                        Some((sd_launcher_core::profiles::ModLoader::Quilt, v.clone()))
                                                    } else if let Some(v) = pack.dependencies.get("forge") {
                                                        Some((sd_launcher_core::profiles::ModLoader::Forge, v.clone()))
                                                    } else if let Some(v) = pack.dependencies.get("neoforge") {
                                                        Some((sd_launcher_core::profiles::ModLoader::NeoForge, v.clone()))
                                                    } else { None };
                                                    Ok(DownloadFinished {
                                                        message: format!("Modpack '{}' installed. Its Minecraft and loader requirements were applied to the profile.", pack.name),
                                                        profile_id,
                                                        minecraft_version,
                                                        loader,
                                                    })
                                                } else {
                                                    let directory = match hit.project_type.as_str() {
                                                        "mod" => profile.mods_dir(&layout),
                                                        "resourcepack" => profile.resourcepacks_dir(&layout),
                                                        "shader" => profile.shaderpacks_dir(&layout),
                                                        _ => return Err("Unsupported Modrinth project type.".into()),
                                                    };
                                                    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
                                                    let destination = directory.join(&file.filename);
                                                    let task = sd_launcher_core::download::DownloadTask::new(
                                                        file.url.clone(), destination, format!("Modrinth: {}", hit.title)
                                                    ).with_sha1(file.hashes.sha1.clone());
                                                    sd_launcher_core::download::download_file(&task, Some(callback), Some(cancel_flag), true)
                                                        .await.map_err(|e| e.to_string())?;
                                                    Ok(DownloadFinished {
                                                        message: format!("Installed {} into {}.", hit.title, directory.display()),
                                                        profile_id,
                                                        minecraft_version: None,
                                                        loader: None,
                                                    })
                                                }
                                            })
                                        })();
                                        let _ = tx.send(result);
                                    });
                                } else {
                                    self.status = "Create or select an installation profile before installing projects.".into();
                                }
                            }
                        });
                    }
                });
            }
            page @ (Page::Mods | Page::ResourcePacks | Page::Shaders) => {
                ui.heading(page.label());
                let folder_name = match page {
                    Page::Mods => "mods",
                    Page::ResourcePacks => "resourcepacks",
                    _ => "shaderpacks",
                };
                ui.label(format!("Local {folder_name} for the selected installation."));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.import_path)
                        .hint_text("Paste full path to .jar or .zip file").desired_width(420.0));
                    if ui.button("Import file").clicked() {
                        if let Some(profile) = self.state.installations.selected() {
                            let destination_dir = match page {
                                Page::Mods => profile.mods_dir(&self.state.layout),
                                Page::ResourcePacks => profile.resourcepacks_dir(&self.state.layout),
                                _ => profile.shaderpacks_dir(&self.state.layout),
                            };
                            let source = std::path::PathBuf::from(self.import_path.trim());
                            let result = match page {
                                Page::Mods => sd_launcher_core::mods::import_mod(&source, &destination_dir),
                                Page::ResourcePacks => sd_launcher_core::resourcepacks::import_pack(&source, &destination_dir),
                                _ => sd_launcher_core::shaders::import_shader(&source, &destination_dir),
                            };
                            match result {
                                Ok(path) => {
                                    self.status = format!("Imported {}.", path.display());
                                    self.import_path.clear();
                                }
                                Err(e) => self.status = format!("Import failed: {e}"),
                            }
                        } else {
                            self.status = "Create or select an installation profile first.".into();
                        }
                    }
                });
                ui.separator();
                if let Some(profile) = self.state.installations.selected() {
                    let directory = match page {
                        Page::Mods => profile.mods_dir(&self.state.layout),
                        Page::ResourcePacks => profile.resourcepacks_dir(&self.state.layout),
                        _ => profile.shaderpacks_dir(&self.state.layout),
                    };
                    ui.small(format!("Folder: {}", directory.display()));
                    let entries: Vec<(std::path::PathBuf, String, bool)> = match page {
                        Page::Mods => sd_launcher_core::mods::list_mods(&directory)
                            .map(|v| v.into_iter().map(|e| (e.path, e.file_name, e.enabled)).collect()).unwrap_or_default(),
                        Page::ResourcePacks => sd_launcher_core::resourcepacks::list_packs(&directory)
                            .map(|v| v.into_iter().map(|e| (e.path, e.file_name, e.enabled)).collect()).unwrap_or_default(),
                        _ => sd_launcher_core::shaders::list_shaders(&directory)
                            .map(|v| v.into_iter().map(|e| (e.path, e.file_name, e.enabled)).collect()).unwrap_or_default(),
                    };
                    if entries.is_empty() {
                        ui.label("No files installed yet.");
                    }
                    for (path, name, enabled) in entries {
                        ui.horizontal(|ui| {
                            ui.label(&name);
                            if ui.small_button(if enabled { "Disable" } else { "Enable" }).clicked() {
                                let result = match page {
                                    Page::Mods => sd_launcher_core::mods::set_enabled(&path, !enabled),
                                    Page::ResourcePacks => sd_launcher_core::resourcepacks::set_enabled(&path, !enabled),
                                    _ => sd_launcher_core::shaders::set_enabled(&path, !enabled),
                                };
                                self.status = result.map(|p| format!("Updated {}.", p.display()))
                                    .unwrap_or_else(|e| format!("Could not update file: {e}"));
                            }
                            if ui.small_button("Remove").clicked() {
                                let result = match page {
                                    Page::Mods => sd_launcher_core::mods::remove_mod(&path),
                                    Page::ResourcePacks => sd_launcher_core::resourcepacks::remove_pack(&path),
                                    _ => sd_launcher_core::shaders::remove_shader(&path),
                                };
                                self.status = result.map(|_| format!("Removed {name}."))
                                    .unwrap_or_else(|e| format!("Could not remove file: {e}"));
                            }
                        });
                    }
                } else {
                    ui.label("Select an installation profile to view its files.");
                }
            }
            Page::Downloads => {
                ui.heading("Downloads");
                ui.label("Background Modrinth downloads:");
                if self.download_rx.is_some() || self.launch_rx.is_some() {
                    ui.label(&self.download_progress);
                    ui.spinner();
                    if ui.button("Cancel active download").clicked() {
                        if let Some(flag) = &self.download_cancel {
                            flag.store(true, std::sync::atomic::Ordering::SeqCst);
                            self.status = "Cancellation requested...".into();
                        }
                    }
                } else if !self.download_progress.is_empty() {
                    ui.label(&self.download_progress);
                    ui.label("Latest download task finished or stopped.");
                } else {
                    ui.label("No active downloads.");
                }
                ui.label("Minecraft version files are downloaded automatically when launching a profile.");
            }
            other => {
                ui.heading(other.label());
                ui.label("Connected to sd_launcher_core module.");
            }
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SD LAUNCHER")
            .with_inner_size([1180.0, 720.0]),
        ..Default::default()
    };
    eframe::run_native(
        "SD LAUNCHER",
        options,
        Box::new(|cc| Ok(Box::new(SdLauncherApp::new(cc)))),
    )
}
