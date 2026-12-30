//! `sd-cli` — headless CLI exercising `sd_launcher_core` functionality.

use sd_launcher_core::accounts::offline;
use sd_launcher_core::optimizer;
use sd_launcher_core::ram;

#[tokio::main]
async fn main() {
    println!("=== SD LAUNCHER Core CLI ===");

    let hw = optimizer::scan_hardware();
    let rec = optimizer::recommend(&hw);
    println!(
        "Hardware: {} ({} cores / {} threads) | {} MB RAM | OS: {} {}",
        hw.cpu_name, hw.cpu_cores, hw.cpu_threads, hw.total_ram_mb, hw.os_name, hw.os_version
    );
    println!(
        "Recommended profile: {} | RAM: {} MB | Render: {} | Sim: {} | Graphics: {}",
        rec.tier, rec.ram_mb, rec.render_distance, rec.simulation_distance, rec.graphics
    );

    let mem = ram::detect_memory();
    println!(
        "RAM check (2048 MB): {:?}",
        ram::validate_ram(2048, &mem).map(|w| if w.is_empty() { "OK".into() } else { w.join("; ") })
    );

    let oa = offline::create("PlayerOne").expect("offline account creation");
    println!("Offline account sample: {} ({})", oa.username, oa.uuid);

    let java = sd_launcher_core::java::detect_java_runtimes();
    println!("Detected Java runtimes: {}", java.len());
}
