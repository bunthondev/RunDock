use crate::error::{Error, Result};
use crate::paths::AppPaths;
use crate::postgres::PostgresVersionConfig;
use crate::providers::ToolId;
use crate::services::ServiceConfig;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const PROJECT_CONFIG_FILE: &str = ".manage-apps.toml";

fn default_true() -> bool {
    true
}

/// Global configuration stored at `~/.manage-apps/config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalConfig {
    /// Active global version per tool (`node = "22.14.0"`).
    #[serde(default)]
    pub defaults: BTreeMap<ToolId, String>,

    /// Registered project workspaces shown in the Desktop UI.
    #[serde(default)]
    pub projects: Vec<ProjectEntry>,

    /// Per-version PostgreSQL instance settings (port, user).
    #[serde(default)]
    pub postgres: BTreeMap<String, PostgresVersionConfig>,

    /// Per-version local service settings (Caddy, Mailpit, Nginx).
    #[serde(default)]
    pub services: BTreeMap<String, ServiceConfig>,

    /// Keep desktop app alive in the menu bar / system tray when closing the window.
    #[serde(default = "default_true")]
    pub keep_in_tray: bool,
}

impl Default for GlobalConfig {
    fn default() -> Self {
        Self {
            defaults: BTreeMap::new(),
            projects: Vec::new(),
            postgres: BTreeMap::new(),
            services: BTreeMap::new(),
            keep_in_tray: true,
        }
    }
}

/// Portable JSON snapshot for exporting / importing ManageApps setup across machines.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupSnapshot {
    pub schema_version: u32,
    pub exported_at: String,
    pub defaults: BTreeMap<ToolId, String>,
    pub postgres: BTreeMap<String, PostgresVersionConfig>,
    pub services: BTreeMap<String, ServiceConfig>,
    pub projects: Vec<ProjectEntry>,
    pub keep_in_tray: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectEntry {
    pub name: String,
    pub path: String,
}

impl GlobalConfig {
    pub fn load(paths: &AppPaths) -> Result<Self> {
        let file = paths.config_file();
        if !file.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(&file).map_err(|source| Error::IoPath {
            path: file,
            source,
        })?;
        Ok(toml::from_str(&raw)?)
    }

    pub fn save(&self, paths: &AppPaths) -> Result<()> {
        paths.ensure_layout()?;
        let file = paths.config_file();
        let serialized = toml::to_string_pretty(self)?;
        fs::write(&file, serialized).map_err(|source| Error::IoPath {
            path: file,
            source,
        })?;
        Ok(())
    }

    pub fn default_version(&self, tool: ToolId) -> Option<&str> {
        self.defaults.get(&tool).map(String::as_str)
    }

    pub fn set_default(&mut self, tool: ToolId, version: String) {
        self.defaults.insert(tool, version);
    }

    pub fn clear_default(&mut self, tool: ToolId) {
        self.defaults.remove(&tool);
    }

    pub fn register_project(&mut self, dir: &Path) {
        let normalized = dir
            .canonicalize()
            .unwrap_or_else(|_| dir.to_path_buf())
            .to_string_lossy()
            .to_string();
        if self.projects.iter().any(|p| p.path == normalized) {
            return;
        }
        let name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Project")
            .to_string();
        self.projects.push(ProjectEntry {
            name,
            path: normalized,
        });
    }

    pub fn remove_project(&mut self, path: &str) {
        self.projects.retain(|p| p.path != path);
    }
}

/// Native per-project config file `.manage-apps.toml`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectConfig {
    #[serde(default)]
    pub tools: BTreeMap<ToolId, String>,
}

impl ProjectConfig {
    pub fn load_from_dir(dir: &Path) -> Result<Option<Self>> {
        let file = dir.join(PROJECT_CONFIG_FILE);
        if !file.exists() {
            return Ok(None);
        }
        let raw = fs::read_to_string(&file).map_err(|source| Error::IoPath {
            path: file,
            source,
        })?;
        Ok(Some(toml::from_str(&raw)?))
    }

    pub fn save_to_dir(&self, dir: &Path) -> Result<PathBuf> {
        let file = dir.join(PROJECT_CONFIG_FILE);
        let serialized = toml::to_string_pretty(self)?;
        fs::write(&file, serialized).map_err(|source| Error::IoPath {
            path: file.clone(),
            source,
        })?;
        Ok(file)
    }
}

/// Describes where a version requirement was resolved from.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResolvedSource {
    pub version: String,
    pub source: String,
    pub path: Option<String>,
}

/// Walks up from `start_dir` looking for `.manage-apps.toml`, `.tool-versions`,
/// and standard ecosystem version files (`.nvmrc`, `.node-version`, `.python-version`,
/// `.php-version`, `package.json` `packageManager`).
pub fn resolve_project_version(start_dir: &Path, tool: ToolId) -> Option<ResolvedSource> {
    let mut current = Some(start_dir);
    while let Some(dir) = current {
        // 1. Native `.manage-apps.toml`
        let native = dir.join(PROJECT_CONFIG_FILE);
        if native.is_file()
            && let Ok(raw) = fs::read_to_string(&native)
            && let Ok(cfg) = toml::from_str::<ProjectConfig>(&raw)
            && let Some(ver) = cfg.tools.get(&tool)
            && !ver.trim().is_empty()
        {
            return Some(ResolvedSource {
                version: ver.trim().to_string(),
                source: PROJECT_CONFIG_FILE.to_string(),
                path: Some(native.to_string_lossy().to_string()),
            });
        }

        // 2. `.tool-versions` (asdf / mise compatible)
        let tv = dir.join(".tool-versions");
        if tv.is_file()
            && let Ok(raw) = fs::read_to_string(&tv)
            && let Some(ver) = parse_tool_versions(&raw, tool)
        {
            return Some(ResolvedSource {
                version: ver,
                source: ".tool-versions".to_string(),
                path: Some(tv.to_string_lossy().to_string()),
            });
        }

        // 3. Ecosystem-specific version files
        if let Some(found) = check_ecosystem_files(dir, tool) {
            return Some(found);
        }

        current = dir.parent();
    }
    None
}

/// Reads all configured tool pins in a single directory (combining `.manage-apps.toml`,
/// `.tool-versions`, and ecosystem files in priority order).
pub fn inspect_directory_pins(dir: &Path) -> BTreeMap<ToolId, ResolvedSource> {
    let mut result = BTreeMap::new();
    for tool in ToolId::all() {
        // Check ONLY this directory (not parents) so project inspection is exact
        let native = dir.join(PROJECT_CONFIG_FILE);
        if native.is_file()
            && let Ok(raw) = fs::read_to_string(&native)
            && let Ok(cfg) = toml::from_str::<ProjectConfig>(&raw)
            && let Some(ver) = cfg.tools.get(tool)
            && !ver.trim().is_empty()
        {
            result.insert(
                *tool,
                ResolvedSource {
                    version: ver.trim().to_string(),
                    source: PROJECT_CONFIG_FILE.to_string(),
                    path: Some(native.to_string_lossy().to_string()),
                },
            );
            continue;
        }
        let tv = dir.join(".tool-versions");
        if tv.is_file()
            && let Ok(raw) = fs::read_to_string(&tv)
            && let Some(ver) = parse_tool_versions(&raw, *tool)
        {
            result.insert(
                *tool,
                ResolvedSource {
                    version: ver,
                    source: ".tool-versions".to_string(),
                    path: Some(tv.to_string_lossy().to_string()),
                },
            );
            continue;
        }
        if let Some(found) = check_ecosystem_files(dir, *tool) {
            result.insert(*tool, found);
        }
    }
    result
}

fn parse_tool_versions(content: &str, tool: ToolId) -> Option<String> {
    let aliases: &[&str] = match tool {
        ToolId::Node => &["node", "nodejs"],
        ToolId::Python => &["python"],
        ToolId::Php => &["php"],
        ToolId::Go => &["go", "golang"],
        ToolId::Bun => &["bun"],
        ToolId::Deno => &["deno"],
        ToolId::Java => &["java", "jdk", "openjdk"],
        ToolId::Pnpm => &["pnpm"],
        ToolId::Yarn => &["yarn"],
        ToolId::Composer => &["composer"],
        ToolId::Uv => &["uv"],
        ToolId::Postgres => &["postgres", "postgresql"],
        ToolId::Caddy => &["caddy"],
        ToolId::Mailpit => &["mailpit"],
        ToolId::Nginx => &["nginx"],
    };

    for line in content.lines() {
        let stripped = line.split('#').next().unwrap_or("").trim();
        if stripped.is_empty() {
            continue;
        }
        let mut parts = stripped.split_whitespace();
        if let (Some(name), Some(ver)) = (parts.next(), parts.next())
            && aliases.iter().any(|a| a.eq_ignore_ascii_case(name))
        {
            return Some(ver.to_string());
        }
    }
    None
}

fn check_ecosystem_files(dir: &Path, tool: ToolId) -> Option<ResolvedSource> {
    match tool {
        ToolId::Node => {
            for filename in [".node-version", ".nvmrc"] {
                if let Some(ver) = read_single_line_version(&dir.join(filename)) {
                    return Some(ResolvedSource {
                        version: ver,
                        source: filename.to_string(),
                        path: Some(dir.join(filename).to_string_lossy().to_string()),
                    });
                }
            }
            None
        }
        ToolId::Python => read_named_version_file(dir, ".python-version"),
        ToolId::Php => read_named_version_file(dir, ".php-version"),
        ToolId::Bun => read_named_version_file(dir, ".bun-version"),
        ToolId::Deno => read_named_version_file(dir, ".deno-version"),
        ToolId::Java => read_named_version_file(dir, ".java-version"),
        ToolId::Go => {
            if let Some(found) = read_named_version_file(dir, ".go-version") {
                return Some(found);
            }
            let gomod = dir.join("go.mod");
            if gomod.is_file()
                && let Ok(raw) = fs::read_to_string(&gomod)
            {
                for line in raw.lines() {
                    let trimmed = line.trim();
                    if let Some(rest) = trimmed.strip_prefix("go ") {
                        let ver = rest.trim();
                        if ver.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                            return Some(ResolvedSource {
                                version: ver.to_string(),
                                source: "go.mod".to_string(),
                                path: Some(gomod.to_string_lossy().to_string()),
                            });
                        }
                    }
                }
            }
            None
        }
        ToolId::Pnpm => read_package_manager_field(dir, "pnpm@"),
        ToolId::Yarn => read_package_manager_field(dir, "yarn@"),
        _ => None,
    }
}

fn read_named_version_file(dir: &Path, filename: &str) -> Option<ResolvedSource> {
    let p = dir.join(filename);
    read_single_line_version(&p).map(|ver| ResolvedSource {
        version: ver,
        source: filename.to_string(),
        path: Some(p.to_string_lossy().to_string()),
    })
}

fn read_package_manager_field(dir: &Path, prefix: &str) -> Option<ResolvedSource> {
    let pkg = dir.join("package.json");
    if pkg.is_file()
        && let Ok(raw) = fs::read_to_string(&pkg)
        && let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(pm) = json.get("packageManager").and_then(|v| v.as_str())
        && let Some(rest) = pm.strip_prefix(prefix)
    {
        let clean = rest.split('+').next().unwrap_or(rest).trim();
        if !clean.is_empty() {
            return Some(ResolvedSource {
                version: clean.to_string(),
                source: "package.json".to_string(),
                path: Some(pkg.to_string_lossy().to_string()),
            });
        }
    }
    None
}

fn read_single_line_version(path: &Path) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    let raw = fs::read_to_string(path).ok()?;
    for line in raw.lines() {
        let clean = line.trim();
        if !clean.is_empty() && !clean.starts_with('#') {
            return Some(clean.trim_start_matches(['v', 'V']).to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_project_resolution_hierarchy() {
        let dir = tempdir().unwrap();
        let child = dir.path().join("packages/web");
        fs::create_dir_all(&child).unwrap();

        fs::write(dir.path().join(".nvmrc"), "v22.14.0\n").unwrap();
        fs::write(
            dir.path().join("package.json"),
            r#"{"packageManager": "pnpm@10.6.0+sha256.abc"}"#,
        )
        .unwrap();

        let node = resolve_project_version(&child, ToolId::Node).unwrap();
        assert_eq!(node.version, "22.14.0");
        assert_eq!(node.source, ".nvmrc");

        let pnpm = resolve_project_version(&child, ToolId::Pnpm).unwrap();
        assert_eq!(pnpm.version, "10.6.0");
        assert_eq!(pnpm.source, "package.json");

        // Native `.manage-apps.toml` overrides `.nvmrc`
        let mut cfg = ProjectConfig::default();
        cfg.tools.insert(ToolId::Node, "20.18.0".into());
        cfg.save_to_dir(&child).unwrap();

        let overridden = resolve_project_version(&child, ToolId::Node).unwrap();
        assert_eq!(overridden.version, "20.18.0");
        assert_eq!(overridden.source, ".manage-apps.toml");
    }
}
