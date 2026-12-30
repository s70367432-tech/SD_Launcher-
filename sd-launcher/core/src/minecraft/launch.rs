//! Launch-argument generation.
//!
//! Produces the exact command line Minecraft expects for a given version,
//! account, Java runtime and installation — handling both modern
//! (`arguments`) and legacy (`minecraftArguments`) version JSON, rule
//! evaluation, placeholder substitution, RAM allocation and mod loaders.

use crate::accounts::Account;
use crate::error::{Error, Result};
use crate::java::JavaRuntime;
use crate::minecraft::libraries::RuleContext;
use crate::minecraft::manifest::VersionInfo;
use crate::paths::Layout;
use crate::profiles::Installation;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;

/// The fully resolved plan used to spawn the game process.
#[derive(Clone, Debug)]
pub struct LaunchPlan {
    pub java_executable: PathBuf,
    pub working_directory: PathBuf,
    pub jvm_args: Vec<String>,
    pub main_class: String,
    pub game_args: Vec<String>,
    pub classpath: Vec<PathBuf>,
    pub version_id: String,
    pub loader_name: String,
}

/// Inputs needed to build a [`LaunchPlan`].
pub struct LaunchRequest<'a> {
    pub installation: &'a Installation,
    pub version: &'a VersionInfo,
    pub account: &'a Account,
    pub java: &'a JavaRuntime,
    pub layout: &'a Layout,
    pub natives_dir: PathBuf,
    pub classpath: Vec<PathBuf>,
    /// Custom window resolution (enables the `has_custom_resolution` feature).
    pub resolution: Option<(u32, u32)>,
    /// Target OS for rule evaluation (defaults to Windows).
    pub target_os: &'a str,
}

fn classpath_string(cp: &[PathBuf], sep: &str) -> String {
    cp.iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(sep)
}

/// Build the launch plan.
pub fn build_launch_plan(req: &LaunchRequest) -> Result<LaunchPlan> {
    let sep = if req.target_os == "windows" { ";" } else { ":" };
    let game_dir = req.installation.game_directory(req.layout);
    let assets_dir = req.layout.assets.clone();
    let asset_index = req
        .version
        .asset_index_id()
        .unwrap_or("legacy")
        .to_string();

    let (username, uuid, access_token, user_type) = match req.account {
        Account::Microsoft(m) => (m.username.clone(), m.uuid.clone(), m.access_token.clone(), "msa".to_string()),
        Account::Offline(o) => (o.username.clone(), o.uuid.clone(), o.uuid.clone(), "mojang".to_string()),
    };

    let mut features = std::collections::HashSet::new();
    if req.resolution.is_some() {
        features.insert("has_custom_resolution".to_string());
    }
    let ctx = RuleContext {
        os: req.target_os.to_string(),
        arch: "x86_64".to_string(),
        features,
    };

    let mut map: HashMap<&str, String> = HashMap::new();
    map.insert("auth_player_name", username.clone());
    map.insert("version_name", req.version.id.clone());
    map.insert("version_type", "SDLauncher".to_string());
    map.insert("game_directory", game_dir.to_string_lossy().into_owned());
    map.insert("assets_root", assets_dir.to_string_lossy().into_owned());
    map.insert("assets_index_name", asset_index);
    map.insert("auth_uuid", uuid.clone());
    map.insert("auth_access_token", access_token.clone());
    map.insert("user_type", user_type);
    map.insert("user_properties", "{}".to_string());
    map.insert("natives_directory", req.natives_dir.to_string_lossy().into_owned());
    map.insert("launcher_name", "SDLauncher".to_string());
    map.insert("launcher_version", env!("CARGO_PKG_VERSION").to_string());
    map.insert("classpath", classpath_string(&req.classpath, sep));
    map.insert("classpath_separator", sep.to_string());
    map.insert(
        "primary_jar",
        req.classpath
            .last()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
    );
    map.insert("library_directory", req.layout.libraries.to_string_lossy().into_owned());
    if let Some((w, h)) = req.resolution {
        map.insert("resolution_width", w.to_string());
        map.insert("resolution_height", h.to_string());
    }

    // ---- JVM arguments ----
    let mut jvm_args = Vec::new();
    // RAM allocation.
    jvm_args.push(format!("-Xmx{}M", req.installation.ram_mb));
    jvm_args.push(format!("-Xms{}M", req.installation.ram_mb.min(1024)));

    match &req.version.arguments {
        Some(args) => {
            flatten_args(&args.jvm, &ctx, &map, &mut jvm_args);
        }
        None => {
            // Legacy (<1.13): a fixed, sensible JVM set.
            jvm_args.extend_from_slice(&[
                "-XX:+UnlockExperimentalVMOptions".into(),
                "-XX:+UseG1GC".into(),
                "-XX:G1NewSizePercent=20".into(),
                "-XX:G1ReservePercent=20".into(),
                "-XX:MaxGCPauseMillis=50".into(),
                "-XX:G1HeapRegionSize=32M".into(),
                format!("-Djava.library.path={}", req.natives_dir.to_string_lossy()),
                "-cp".into(),
                classpath_string(&req.classpath, sep),
            ]);
        }
    }
    // User-supplied extra JVM args.
    jvm_args.extend(req.installation.jvm_args.iter().cloned());

    // ---- Game arguments ----
    let mut game_args = Vec::new();
    match &req.version.arguments {
        Some(args) => {
            flatten_args(&args.game, &ctx, &map, &mut game_args);
        }
        None => {
            if let Some(legacy) = &req.version.minecraft_arguments {
                for tok in legacy.split_whitespace() {
                    game_args.push(subst(tok, &map));
                }
            }
        }
    }
    game_args.extend(req.installation.game_args.iter().cloned());

    Ok(LaunchPlan {
        java_executable: req.java.executable.clone(),
        working_directory: game_dir,
        jvm_args,
        main_class: req.version.main_class().to_string(),
        game_args,
        classpath: req.classpath.clone(),
        version_id: req.version.id.clone(),
        loader_name: req.installation.loader.to_string(),
    })
}

/// Flatten a list of argument descriptors (string | {rules, value}) into a
/// concrete argument vector, evaluating rules and substituting placeholders.
fn flatten_args(args: &[Value], ctx: &RuleContext, map: &HashMap<&str, String>, out: &mut Vec<String>) {
    for v in args {
        if let Value::String(s) = v {
            out.push(subst(s, map));
        } else if let Value::Object(o) = v {
            let rules = o.get("rules");
            let allowed = match rules {
                Some(Value::Array(arr)) => {
                    let r: Vec<crate::minecraft::libraries::Rule> =
                        serde_json::from_value(Value::Array(arr.clone())).unwrap_or_default();
                    crate::minecraft::libraries::eval_rules(&r, ctx)
                }
                _ => true,
            };
            if !allowed {
                continue;
            }
            if let Some(value) = o.get("value") {
                match value {
                    Value::String(s) => out.push(subst(s, map)),
                    Value::Array(arr) => {
                        for item in arr {
                            if let Value::String(s) = item {
                                out.push(subst(s, map));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Substitute `${key}` placeholders using `map`. Unknown keys are left intact.
fn subst(input: &str, map: &HashMap<&str, String>) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() && bytes[i + 1] == b'{' {
            // find matching '}'
            if let Some(end) = input[i + 2..].find('}') {
                let key = &input[i + 2..i + 2 + end];
                if let Some(val) = map.get(key) {
                    out.push_str(val);
                } else {
                    out.push_str(&input[i..i + 2 + end + 1]);
                }
                i = i + 2 + end + 1;
                continue;
            }
        }
        out.push(input.as_bytes()[i] as char);
        i += 1;
    }
    out
}

/// Validate that an installation is ready to launch. Returns a list of
/// human-readable warnings; hard failures are returned as `Err`.
pub fn validate_launch(
    installation: &Installation,
    version: &VersionInfo,
    account: Option<&Account>,
    java: Option<&JavaRuntime>,
    layout: &Layout,
) -> Result<Vec<String>> {
    let mut warnings = Vec::new();

    if account.is_none() {
        return Err(Error::AuthRequired);
    }
    let account = account.unwrap();
    if account.is_offline() {
        warnings.push(
            "Offline account: authenticated multiplayer and online services are unavailable."
                .into(),
        );
    }

    let client_jar = crate::minecraft::version::client_jar_path(layout, &version.id);
    if !client_jar.exists() {
        return Err(Error::MissingFile(client_jar));
    }

    let java = java.ok_or_else(|| Error::JavaNotFound("no Java runtime selected".into()))?;
    if !java.executable.exists() {
        return Err(Error::JavaNotFound(java.executable.display().to_string()));
    }
    if java.major < version.required_java_major() {
        warnings.push(format!(
            "Selected Java {} is below the version's requirement (Java {}).",
            java.major,
            version.required_java_major()
        ));
    }

    // RAM sanity.
    if installation.ram_mb < 512 {
        return Err(Error::validation("RAM allocation is below 512 MiB"));
    }

    // Asset index presence (best-effort).
    if let Some(idx) = &version.asset_index {
        let p = layout.asset_indexes.join(format!("{}.json", idx.id));
        if !p.exists() {
            warnings.push(format!("Asset index '{}' is not installed yet.", idx.id));
        }
    }

    Ok(warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::minecraft::manifest::parse_version_json;
    use crate::accounts::offline;

    fn sample_version() -> VersionInfo {
        let json = r#"{
            "id":"1.20.4",
            "type":"release",
            "mainClass":"net.minecraft.client.main.Main",
            "assets":"1.20.4",
            "arguments":{
              "jvm":["-Xmx2G",{"rules":[{"action":"allow","os":{"name":"windows"}}],"value":["-Xss1M","-Dos=windows"]}],
              "game":["--username","${auth_player_name}","--version","${version_name}","--gameDir","${game_directory}","--accessToken","${auth_access_token}"]
            },
            "libraries":[{"name":"com.mojang:patchy:1.1"}]
        }"#;
        parse_version_json(json).unwrap()
    }

    #[test]
    fn build_plan_substitutes_and_filters_rules() {
        let v = sample_version();
        let oa = Account::Offline(offline::create("Steve").unwrap());
        let java = crate::java::JavaRuntime {
            id: "java".into(),
            name: "Java 17".into(),
            executable: PathBuf::from("java"),
            major: 17,
            vendor: "Oracle".into(),
            arch: "x86_64".into(),
            source: "test".into(),
        };
        let layout = Layout::new(std::path::Path::new("/tmp/sdtest"));
        let inst = Installation {
            id: "i".into(),
            name: "Test".into(),
            version_id: "1.20.4".into(),
            loader: crate::profiles::ModLoader::Vanilla,
            loader_version: None,
            java_id: None,
            ram_mb: 2048,
            game_dir: None,
            jvm_args: vec![],
            game_args: vec![],
            last_played: None,
            created: chrono::Utc::now(),
            icon: None,
        };
        let req = LaunchRequest {
            installation: &inst,
            version: &v,
            account: &oa,
            java: &java,
            layout: &layout,
            natives_dir: PathBuf::from("/tmp/sdtest/natives"),
            classpath: vec![PathBuf::from("/tmp/sdtest/client.jar")],
            resolution: None,
            target_os: "windows",
        };
        let plan = build_launch_plan(&req).unwrap();
        assert_eq!(plan.main_class, "net.minecraft.client.main.Main");
        assert!(plan.jvm_args.contains(&"-Xmx2048M".to_string()));
        // Windows-only rule should be included on windows target.
        assert!(plan.jvm_args.iter().any(|a| a.contains("-Dos=windows")));
        // Game args should have substituted the username.
        let pos = plan.game_args.iter().position(|a| a == "--username").unwrap();
        assert_eq!(plan.game_args[pos + 1], "Steve");
        // Offline account uses mojang user type and dummy token.
        let ut = plan.game_args.iter().position(|a| a == "--accessToken").unwrap();
        assert!(!plan.game_args[ut + 1].is_empty());
    }
}
