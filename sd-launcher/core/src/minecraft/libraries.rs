//! Library model, rule evaluation and Maven-coordinate helpers.
//!
//! These mirror the structures in Mojang's `version.json` so the launcher can
//! resolve the exact classpath, natives and JVM/game arguments Minecraft expects.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// A single library entry from `version.json`.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub name: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub downloads: Option<LibraryDownloads>,
    #[serde(default)]
    pub natives: Option<HashMap<String, String>>,
    #[serde(default)]
    pub rules: Option<Vec<Rule>>,
    #[serde(default)]
    pub extract: Option<Extract>,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub checksums: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct LibraryDownloads {
    #[serde(default)]
    pub artifact: Option<Artifact>,
    #[serde(default)]
    pub classifiers: Option<HashMap<String, Artifact>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Artifact {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Extract {
    #[serde(default)]
    pub exclude: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Rule {
    pub action: String, // "allow" | "disallow"
    #[serde(default)]
    pub os: Option<OsRule>,
    #[serde(default)]
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct OsRule {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
}

/// Context used when evaluating rules.
#[derive(Clone, Debug, Default)]
pub struct RuleContext {
    /// OS name used by Minecraft rules: `windows`, `linux` or `osx`.
    pub os: String,
    /// Architecture: `x86`, `x86_64`, `arm64`, ...
    pub arch: String,
    /// Enabled feature flags (e.g. `has_custom_resolution`).
    pub features: HashSet<String>,
}

impl RuleContext {
    /// A context targeting Windows (the launcher's primary platform).
    pub fn windows() -> Self {
        Self {
            os: "windows".into(),
            arch: "x86_64".into(),
            features: HashSet::new(),
        }
    }

    /// A context for the current host OS (used in tests / headless validation).
    pub fn current() -> Self {
        let os = match std::env::consts::OS {
            "windows" => "windows",
            "macos" => "osx",
            _ => "linux",
        };
        let arch = match std::env::consts::ARCH {
            "x86_64" => "x86_64",
            "x86" => "x86",
            "aarch64" => "arm64",
            other => other,
        };
        Self {
            os: os.into(),
            arch: arch.into(),
            features: HashSet::new(),
        }
    }
}

fn os_matches(rule_os: &Option<OsRule>, ctx: &RuleContext) -> bool {
    let Some(osr) = rule_os else { return true };
    if let Some(name) = &osr.name {
        if name != &ctx.os {
            return false;
        }
    }
    if let Some(arch) = &osr.arch {
        if arch != &ctx.arch {
            return false;
        }
    }
    // `version` is a regex against the OS version; we don't model it for libraries.
    true
}

fn features_match(features: &Option<HashMap<String, bool>>, ctx: &RuleContext) -> bool {
    let Some(feats) = features else { return true };
    for (k, v) in feats {
        // A feature rule passes when the required flag equals the requested value.
        if ctx.features.contains(k) != *v {
            return false;
        }
    }
    true
}

/// Evaluate a list of rules. Returns whether the element should be included.
/// The last matching rule wins; if none match, the default is *included*.
pub fn eval_rules(rules: &[Rule], ctx: &RuleContext) -> bool {
    let mut result = true;
    for rule in rules {
        if os_matches(&rule.os, ctx) && features_match(&rule.features, ctx) {
            result = rule.action == "allow";
        }
    }
    result
}

/// Convert a Maven coordinate (`group:artifact:version[:classifier][@ext]`) to a
/// repository-relative jar path.
pub fn maven_path(name: &str) -> String {
    // Handle optional extension suffix like `:jar` or `@zip`.
    let (name, ext) = match name.split_once('@') {
        Some((n, e)) => (n, e),
        None => (name, "jar"),
    };
    let parts: Vec<&str> = name.split(':').collect();
    let group = parts.first().copied().unwrap_or("");
    let artifact = parts.get(1).copied().unwrap_or("");
    let version = parts.get(2).copied().unwrap_or("");
    let classifier = parts.get(3).copied();
    let group_path = group.replace('.', "/");
    let mut file = format!("{artifact}-{version}");
    if let Some(c) = classifier {
        file.push_str(&format!("-{c}"));
    }
    format!("{group_path}/{artifact}/{version}/{file}.{ext}")
}

/// Resolve the local filesystem path of a library's main artifact.
pub fn library_path(lib: &Library, libraries_dir: &std::path::Path) -> std::path::PathBuf {
    let path = lib
        .downloads
        .as_ref()
        .and_then(|d| d.artifact.as_ref())
        .and_then(|a| a.path.clone())
        .unwrap_or_else(|| maven_path(&lib.name));
    libraries_dir.join(path)
}

/// Resolve the download URL for a library's main artifact.
pub fn library_url(lib: &Library) -> Option<String> {
    if let Some(d) = &lib.downloads {
        if let Some(a) = &d.artifact {
            if let Some(url) = &a.url {
                return Some(url.clone());
            }
        }
    }
    let base = lib.url.as_ref()?;
    Some(format!("{base}{}", maven_path(&lib.name)))
}

/// Pick the native classifier key for the current context (e.g. `natives-windows`).
pub fn native_classifier(lib: &Library, ctx: &RuleContext) -> Option<String> {
    let natives = lib.natives.as_ref()?;
    // Try OS-specific arch first, then plain OS.
    let arch_suffix = match ctx.arch.as_str() {
        "x86_64" => "x86_64",
        "x86" => "x86",
        "arm64" => "arm64",
        _ => "",
    };
    if !arch_suffix.is_empty() {
        if let Some(v) = natives.get(&format!("{}-{}", ctx.os, arch_suffix)) {
            return Some(v.clone());
        }
    }
    natives.get(&ctx.os).cloned()
}

/// Resolve the local path of a native artifact for `classifier`.
pub fn native_path(
    lib: &Library,
    classifier: &str,
    libraries_dir: &std::path::Path,
) -> std::path::PathBuf {
    // Build a coordinate with the classifier inserted.
    let base = lib.name.rsplit_once('@').map(|(n, _)| n).unwrap_or(&lib.name);
    let mut parts: Vec<&str> = base.split(':').collect();
    // group:artifact:version -> insert classifier as 4th element
    if parts.len() >= 3 {
        parts.insert(3, classifier);
    }
    let coord = parts.join(":");
    let path = lib
        .downloads
        .as_ref()
        .and_then(|d| d.classifiers.as_ref())
        .and_then(|c| c.get(classifier))
        .and_then(|a| a.path.clone())
        .unwrap_or_else(|| maven_path(&coord));
    libraries_dir.join(path)
}

/// Resolve the download URL of a native artifact.
pub fn native_url(lib: &Library, classifier: &str) -> Option<String> {
    if let Some(d) = &lib.downloads {
        if let Some(c) = &d.classifiers {
            if let Some(a) = c.get(classifier) {
                if let Some(url) = &a.url {
                    return Some(url.clone());
                }
            }
        }
    }
    let base = lib.url.as_ref()?;
    let raw = lib.name.rsplit_once('@').map(|(n, _)| n).unwrap_or(&lib.name);
    let mut parts: Vec<&str> = raw.split(':').collect();
    if parts.len() >= 3 {
        parts.insert(3, classifier);
    }
    let coord = parts.join(":");
    Some(format!("{base}{}", maven_path(&coord)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maven_path_basic() {
        assert_eq!(
            maven_path("com.mojang:patchy:1.1"),
            "com/mojang/patchy/1.1/patchy-1.1.jar"
        );
    }

    #[test]
    fn maven_path_with_classifier() {
        let p = maven_path("org.lwjgl:lwjgl:3.3.1:natives-windows");
        assert_eq!(p, "org/lwjgl/lwjgl/3.3.1/lwjgl-3.3.1-natives-windows.jar");
    }

    #[test]
    fn maven_path_with_extension() {
        let p = maven_path("com.example:foo:1.0@zip");
        assert_eq!(p, "com/example/foo/1.0/foo-1.0.zip");
    }

    #[test]
    fn rule_os_windows_includes() {
        let lib: Library = serde_json::from_str(
            r#"{"name":"x:y:1","rules":[{"action":"allow","os":{"name":"windows"}}]}"#,
        )
        .unwrap();
        let w = RuleContext::windows();
        let l = RuleContext::linux();
        assert!(eval_rules(lib.rules.as_ref().unwrap(), &w));
        assert!(!eval_rules(lib.rules.as_ref().unwrap(), &l));
    }

    #[test]
    fn rule_default_include() {
        let lib: Library = serde_json::from_str(r#"{"name":"x:y:1"}"#).unwrap();
        assert!(eval_rules(lib.rules.as_ref().unwrap_or(&vec![]), &RuleContext::windows()));
    }

    #[test]
    fn rule_disallow_other_os() {
        let lib: Library = serde_json::from_str(
            r#"{"name":"x:y:1","rules":[{"action":"allow","os":{"name":"linux"}},{"action":"disallow","os":{"name":"osx"}}]}"#,
        )
        .unwrap();
        let rules = lib.rules.as_ref().unwrap();
        assert!(eval_rules(rules, &RuleContext::linux()));
        assert!(!eval_rules(rules, &RuleContext { os: "osx".into(), ..RuleContext::windows() }));
    }
}
