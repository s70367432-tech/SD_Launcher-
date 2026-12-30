//! Installing a Minecraft version: planning downloads, fetching libraries,
//! assets and native binaries, and extracting natives.

use crate::download::{download_file, extract_zip, DownloadTask, ProgressCallback};
use crate::error::{Error, ProgressPhase, Result};
use crate::minecraft::assets::{asset_object_path, asset_object_url, fetch_asset_index};
use crate::minecraft::libraries::{
    eval_rules, library_path, library_url, native_classifier, native_path, native_url, Library,
};
use crate::minecraft::manifest::{AssetIndexRef, VersionInfo};
use crate::paths::Layout;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// A native library that must be downloaded and extracted.
pub struct NativeTarget {
    pub task: DownloadTask,
    pub extract_to: PathBuf,
}

/// Result of installing a version.
pub struct InstallResult {
    pub client_jar: PathBuf,
    pub natives_dir: PathBuf,
    /// Full classpath: library jars followed by the client jar.
    pub classpath: Vec<PathBuf>,
}

/// Path of the installed client jar for a version.
pub fn client_jar_path(layout: &Layout, version_id: &str) -> PathBuf {
    layout.versions.join(version_id).join(format!("{version_id}.jar"))
}

/// Path of the extracted natives directory for a version.
pub fn natives_dir_path(layout: &Layout, version_id: &str) -> PathBuf {
    layout.versions.join(version_id).join("natives")
}

/// Build the classpath (library jars + client jar) for launch.
pub fn build_classpath(
    version: &VersionInfo,
    layout: &Layout,
    ctx: &crate::minecraft::libraries::RuleContext,
    client_jar: &std::path::Path,
) -> Vec<PathBuf> {
    let mut cp = Vec::new();
    for lib in &version.libraries {
        if !eval_rules(lib.rules.as_deref().unwrap_or(&[]), ctx) {
            continue;
        }
        if lib
            .natives
            .as_ref()
            .map(|n| !n.is_empty())
            .unwrap_or(false)
        {
            continue; // natives go to the natives dir, not the classpath
        }
        let p = library_path(lib, &layout.libraries);
        if p.exists() {
            cp.push(p);
        }
    }
    cp.push(client_jar.to_path_buf());
    cp
}

/// Plan all downloads needed for a version (client, libraries, natives).
/// Does not perform any network I/O.
pub fn plan_install(
    version: &VersionInfo,
    layout: &Layout,
    ctx: &crate::minecraft::libraries::RuleContext,
) -> Result<(Vec<DownloadTask>, Vec<NativeTarget>, PathBuf)> {
    let mut tasks = Vec::new();
    let mut natives = Vec::new();

    // Client jar.
    let client_jar = client_jar_path(layout, &version.id);
    let client = version
        .client_download()
        .ok_or_else(|| Error::MissingFile(std::path::PathBuf::from("client download missing")))?;
    if let Some(url) = &client.url {
        tasks.push(
            DownloadTask::new(url.clone(), client_jar.clone(), format!("Minecraft {}", version.id))
                .with_sha1(client.sha1.clone()),
        );
    }

    // Libraries + natives.
    for lib in &version.libraries {
        if !eval_rules(lib.rules.as_deref().unwrap_or(&[]), ctx) {
            continue;
        }
        if let Some(classifier) = native_classifier(lib, ctx) {
            let dest = native_path(lib, &classifier, &layout.libraries);
            if let Some(url) = native_url(lib, &classifier) {
                let task = DownloadTask::new(
                    url,
                    dest.clone(),
                    format!("native {}", lib.name),
                )
                .with_sha1(
                    lib.downloads
                        .as_ref()
                        .and_then(|d| d.classifiers.as_ref())
                        .and_then(|c| c.get(&classifier))
                        .and_then(|a| a.sha1.clone()),
                );
                natives.push(NativeTarget {
                    task,
                    extract_to: natives_dir_path(layout, &version.id),
                });
            }
        } else if let Some(url) = library_url(lib) {
            let dest = library_path(lib, &layout.libraries);
            let sha1 = lib
                .downloads
                .as_ref()
                .and_then(|d| d.artifact.as_ref())
                .and_then(|a| a.sha1.clone())
                .or_else(|| lib.sha1.clone());
            tasks.push(
                DownloadTask::new(url, dest, format!("library {}", lib.name)).with_sha1(sha1),
            );
        }
    }

    Ok((tasks, natives, client_jar))
}

/// Plan asset downloads for a version's asset index.
pub async fn plan_assets(
    index: &AssetIndexRef,
    layout: &Layout,
) -> Result<Vec<DownloadTask>> {
    let parsed = fetch_asset_index(&index.url).await?;
    let mut tasks = Vec::new();
    for (_name, obj) in &parsed.objects {
        let dest = asset_object_path(&layout.assets, &obj.hash);
        if dest.exists() {
            continue;
        }
        tasks.push(
            DownloadTask::new(
                asset_object_url(&obj.hash),
                dest,
                format!("asset {}", &obj.hash[..8.min(obj.hash.len())]),
            )
            .with_sha1(Some(obj.hash.clone())),
        );
    }
    Ok(tasks)
}

/// Fully install a version: download client, libraries, natives and assets,
/// verify integrity and extract natives. Returns paths needed for launch.
#[allow(clippy::too_many_arguments)]
pub async fn install_version(
    version: &VersionInfo,
    layout: &Layout,
    ctx: &crate::minecraft::libraries::RuleContext,
    progress: Option<ProgressCallback>,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<InstallResult> {
    let (tasks, natives, client_jar) = plan_install(version, layout, ctx)?;

    for t in &tasks {
        download_file(t, progress.clone(), cancel.clone(), true).await?;
    }

    // Extract natives.
    let natives_dir = natives_dir_path(layout, &version.id);
    std::fs::create_dir_all(&natives_dir)?;
    for n in &natives {
        download_file(&n.task, progress.clone(), cancel.clone(), true).await?;
        extract_zip(&n.task.dest, &natives_dir, &["META-INF/"], cancel.clone())?;
    }

    // Assets.
    if let Some(index) = &version.asset_index {
        let asset_tasks = plan_assets(index, layout).await?;
        for t in &asset_tasks {
            download_file(t, progress.clone(), cancel.clone(), true).await?;
        }
    }

    let classpath = build_classpath(version, layout, ctx, &client_jar);
    Ok(InstallResult {
        client_jar,
        natives_dir,
        classpath,
    })
}
