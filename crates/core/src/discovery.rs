use crate::paths::AppPaths;
use crate::providers::ToolId;
use crate::version;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallSource {
    Managed,
    Homebrew,
    Nvm,
    Corepack,
    PostgresApp,
}

impl InstallSource {
    pub fn label(self) -> &'static str {
        match self {
            InstallSource::Managed => "ManageApps",
            InstallSource::Homebrew => "Homebrew",
            InstallSource::Nvm => "NVM",
            InstallSource::Corepack => "Corepack",
            InstallSource::PostgresApp => "Postgres.app",
        }
    }

    pub fn is_managed(self) -> bool {
        self == InstallSource::Managed
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredVersion {
    pub tool: ToolId,
    pub version: String,
    pub root_path: PathBuf,
    pub bin_dir: PathBuf,
    pub source: InstallSource,
    pub formula: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveSystemVersion {
    pub version: String,
    pub source: InstallSource,
    pub bin_dir: PathBuf,
}

/// Discovers all installed versions for `tool`, combining ManageApps-managed installs
/// (`~/.manage-apps/versions/<tool>`) with external system installs (Homebrew Cellar,
/// NVM, and Postgres.app on macOS).
pub fn discover_all_installed(paths: &AppPaths, tool: ToolId) -> Vec<DiscoveredVersion> {
    let mut by_version: BTreeMap<String, DiscoveredVersion> = BTreeMap::new();

    // 1. ManageApps-managed versions (highest precedence)
    for item in scan_managed(paths, tool) {
        by_version.insert(item.version.clone(), item);
    }

    // 2. External system managers (Homebrew, NVM, Postgres.app)
    if paths.scan_external() {
        for cellar in homebrew_cellar_dirs() {
            for item in scan_homebrew_cellar(&cellar, tool) {
                by_version.entry(item.version.clone()).or_insert(item);
            }
        }

        if tool == ToolId::Node {
            for nvm_dir in nvm_node_dirs() {
                for item in scan_nvm_dir(&nvm_dir) {
                    by_version.entry(item.version.clone()).or_insert(item);
                }
            }
        }

        if tool == ToolId::Pnpm {
            for cp_dir in corepack_dirs() {
                for item in scan_corepack_pnpm_dir(&cp_dir) {
                    by_version.entry(item.version.clone()).or_insert(item);
                }
            }
        }

        if tool == ToolId::Postgres {
            let pg_app = Path::new("/Applications/Postgres.app/Contents/Versions");
            for item in scan_postgres_app_dir(pg_app) {
                by_version.entry(item.version.clone()).or_insert(item);
            }
        }
    }

    let mut list: Vec<DiscoveredVersion> = by_version.into_values().collect();
    list.sort_by(|a, b| version::compare_desc(&a.version, &b.version));
    list
}

/// Finds the best matching installed version for `query` (exact or prefix like `"8.4"` or `"22"`).
pub fn find_installed(paths: &AppPaths, tool: ToolId, query: &str) -> Option<DiscoveredVersion> {
    let all = discover_all_installed(paths, tool);
    let versions: Vec<String> = all.iter().map(|v| v.version.clone()).collect();
    let matched = version::resolve_best(&versions, query)?;
    all.into_iter().find(|v| v.version == matched)
}

/// Detects which discovered version is currently active on the user's system
/// (checking PATH excluding ManageApps shims, NVM default alias, Homebrew linked bins,
/// and Postgres.app's `latest` symlink).
pub fn detect_system_active(
    paths: &AppPaths,
    tool: ToolId,
    discovered: &[DiscoveredVersion],
) -> Option<ActiveSystemVersion> {
    if !paths.scan_external() || discovered.is_empty() {
        return None;
    }

    // 1. Check executable resolved from current PATH (skipping our own shims dir)
    let shims_dir = paths.shims_dir();
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if dir == shims_dir {
                continue;
            }
            for &bin in tool.primary_binaries() {
                let candidate = dir.join(bin);
                if candidate.exists()
                    && let Some(matched) = match_binary_to_discovered(&candidate, discovered)
                {
                    return Some(matched);
                }
            }
        }
    }

    // 2. NVM default alias (important when launched from macOS Finder/Dock without shell PATH)
    if tool == ToolId::Node
        && let Some(nvm_match) = detect_nvm_default_alias(discovered)
    {
        return Some(nvm_match);
    }

    // 2b. Corepack lastKnownGood.json for pnpm
    if tool == ToolId::Pnpm {
        for cp_dir in corepack_dirs() {
            if let Some(cp_match) = detect_corepack_active_pnpm(&cp_dir, discovered) {
                return Some(cp_match);
            }
        }
    }

    // 3. Homebrew linked bin directories (/opt/homebrew/bin, /usr/local/bin)
    for brew_bin in homebrew_bin_dirs() {
        for &bin in tool.primary_binaries() {
            let candidate = brew_bin.join(bin);
            if candidate.exists()
                && let Some(matched) = match_binary_to_discovered(&candidate, discovered)
            {
                return Some(matched);
            }
        }
    }

    // 4. Postgres.app `latest` symlink
    if tool == ToolId::Postgres {
        let latest_link = Path::new("/Applications/Postgres.app/Contents/Versions/latest");
        if let Some(pg_match) = detect_postgres_app_latest(latest_link, discovered) {
            return Some(pg_match);
        }
    }

    None
}

fn match_binary_to_discovered(
    candidate: &Path,
    discovered: &[DiscoveredVersion],
) -> Option<ActiveSystemVersion> {
    let canon_exe = fs::canonicalize(candidate).ok()?;
    for item in discovered {
        if let Ok(canon_root) = fs::canonicalize(&item.root_path)
            && canon_exe.starts_with(&canon_root)
        {
            return Some(ActiveSystemVersion {
                version: item.version.clone(),
                source: item.source,
                bin_dir: item.bin_dir.clone(),
            });
        }
    }
    None
}

fn homebrew_bin_dirs() -> Vec<PathBuf> {
    let mut dirs = BTreeSet::new();
    if let Ok(prefix) = std::env::var("HOMEBREW_PREFIX") {
        let trimmed = prefix.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed).join("bin");
            if p.is_dir() {
                dirs.insert(p);
            }
        }
    }
    for candidate in ["/opt/homebrew/bin", "/usr/local/bin"] {
        let p = PathBuf::from(candidate);
        if p.is_dir() {
            dirs.insert(p);
        }
    }
    dirs.into_iter().collect()
}

fn detect_nvm_default_alias(discovered: &[DiscoveredVersion]) -> Option<ActiveSystemVersion> {
    let nvm_root = std::env::var("NVM_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".nvm")))?;

    resolve_nvm_alias_in_root(&nvm_root, "default", discovered, 0)
}

pub fn resolve_nvm_alias_in_root(
    nvm_root: &Path,
    alias_name: &str,
    discovered: &[DiscoveredVersion],
    depth: usize,
) -> Option<ActiveSystemVersion> {
    if depth > 6 {
        return None;
    }
    let alias_file = nvm_root.join("alias").join(alias_name);
    let raw = fs::read_to_string(&alias_file).ok()?;
    let target = raw.lines().next()?.trim();
    if target.is_empty() || target == "system" {
        return None;
    }

    // Handle nested aliases like `lts/*`, `lts/jod`, or custom aliases
    if target == "node" || target == "stable" {
        return pick_nvm_version("latest", discovered);
    }
    if target.starts_with("lts/") {
        let lts_name = target.trim_start_matches("lts/");
        let lts_file = nvm_root.join("alias").join("lts").join(lts_name);
        if lts_file.is_file() {
            return resolve_nvm_alias_in_root(nvm_root, &format!("lts/{lts_name}"), discovered, depth + 1);
        }
    }
    let nested = nvm_root.join("alias").join(target);
    if nested.is_file() {
        return resolve_nvm_alias_in_root(nvm_root, target, discovered, depth + 1);
    }

    pick_nvm_version(target, discovered)
}

fn pick_nvm_version(query: &str, discovered: &[DiscoveredVersion]) -> Option<ActiveSystemVersion> {
    let nvm_only: Vec<&DiscoveredVersion> = discovered
        .iter()
        .filter(|d| d.source == InstallSource::Nvm)
        .collect();
    let candidates: Vec<String> = nvm_only.iter().map(|d| d.version.clone()).collect();
    let matched = version::resolve_best(&candidates, query)?;
    let item = nvm_only.into_iter().find(|d| d.version == matched)?;
    Some(ActiveSystemVersion {
        version: item.version.clone(),
        source: item.source,
        bin_dir: item.bin_dir.clone(),
    })
}

pub fn detect_postgres_app_latest(
    latest_link: &Path,
    discovered: &[DiscoveredVersion],
) -> Option<ActiveSystemVersion> {
    let target = fs::read_link(latest_link).ok()?;
    let ver = target
        .file_name()
        .and_then(|n| n.to_str())
        .map(version::normalize)?;
    let item = discovered
        .iter()
        .find(|d| d.source == InstallSource::PostgresApp && d.version == ver)?;
    Some(ActiveSystemVersion {
        version: item.version.clone(),
        source: item.source,
        bin_dir: item.bin_dir.clone(),
    })
}

fn corepack_dirs() -> Vec<PathBuf> {
    let mut dirs = BTreeSet::new();
    if let Ok(cp_home) = std::env::var("COREPACK_HOME") {
        let trimmed = cp_home.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_dir() {
                dirs.insert(p);
            }
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        let trimmed = xdg.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed).join("node").join("corepack");
            if p.is_dir() {
                dirs.insert(p);
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        for rel in [".cache/node/corepack", "Library/Caches/node/corepack"] {
            let p = home.join(rel);
            if p.is_dir() {
                dirs.insert(p);
            }
        }
    }
    dirs.into_iter().collect()
}

pub fn scan_corepack_pnpm_dir(corepack_root: &Path) -> Vec<DiscoveredVersion> {
    let pnpm_dir = corepack_root.join("v1").join("pnpm");
    let Ok(entries) = fs::read_dir(&pnpm_dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let root_path = entry.path();
        if !root_path.is_dir() {
            continue;
        }
        let bin_dir = root_path.join("bin");
        let has_entry = bin_dir.join("pnpm.mjs").is_file()
            || bin_dir.join("pnpm.cjs").is_file()
            || bin_dir.join("pnpm").is_file();
        if !has_entry {
            continue;
        }
        let ver = version::normalize(&entry.file_name().to_string_lossy());
        if ver.is_empty() {
            continue;
        }
        items.push(DiscoveredVersion {
            tool: ToolId::Pnpm,
            version: ver,
            root_path,
            bin_dir,
            source: InstallSource::Corepack,
            formula: None,
        });
    }
    items
}

pub fn detect_corepack_active_pnpm(
    corepack_root: &Path,
    discovered: &[DiscoveredVersion],
) -> Option<ActiveSystemVersion> {
    let lkg = corepack_root.join("lastKnownGood.json");
    let raw = fs::read_to_string(&lkg).ok()?;
    let json: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let ver = version::normalize(json.get("pnpm")?.as_str()?);
    let item = discovered.iter().find(|d| d.version == ver)?;
    Some(ActiveSystemVersion {
        version: item.version.clone(),
        source: item.source,
        bin_dir: item.bin_dir.clone(),
    })
}

fn scan_managed(paths: &AppPaths, tool: ToolId) -> Vec<DiscoveredVersion> {
    let dir = paths.tool_versions_dir(tool);
    if !dir.is_dir() {
        return Vec::new();
    }

    let mut items = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return items;
    };
    for entry in entries.flatten() {
        let root_path = entry.path();
        if !root_path.is_dir() {
            continue;
        }
        let ver = entry.file_name().to_string_lossy().to_string();
        if ver.starts_with('.') {
            continue;
        }
        let bin_dir = root_path.join("bin");
        items.push(DiscoveredVersion {
            tool,
            version: ver,
            root_path,
            bin_dir,
            source: InstallSource::Managed,
            formula: None,
        });
    }
    items
}

fn homebrew_cellar_dirs() -> Vec<PathBuf> {
    let mut dirs = BTreeSet::new();
    if let Ok(prefix) = std::env::var("HOMEBREW_PREFIX") {
        let trimmed = prefix.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed).join("Cellar");
            if p.is_dir() {
                dirs.insert(p);
            }
        }
    }
    for candidate in ["/opt/homebrew/Cellar", "/usr/local/Cellar"] {
        let p = PathBuf::from(candidate);
        if p.is_dir() {
            dirs.insert(p);
        }
    }
    dirs.into_iter().collect()
}

pub fn scan_homebrew_cellar(cellar: &Path, tool: ToolId) -> Vec<DiscoveredVersion> {
    let Ok(entries) = fs::read_dir(cellar) else {
        return Vec::new();
    };

    // Map normalized version -> (revision_num, DiscoveredVersion)
    let mut found: BTreeMap<String, (u32, DiscoveredVersion)> = BTreeMap::new();

    for entry in entries.flatten() {
        let formula_dir = entry.path();
        if !formula_dir.is_dir() {
            continue;
        }
        let formula = entry.file_name().to_string_lossy().to_string();
        if !formula_matches_tool(&formula, tool) {
            continue;
        }

        let Ok(ver_entries) = fs::read_dir(&formula_dir) else {
            continue;
        };
        for ver_entry in ver_entries.flatten() {
            let ver_path = ver_entry.path();
            if !ver_path.is_dir() {
                continue;
            }
            let raw_ver = ver_entry.file_name().to_string_lossy().to_string();
            if raw_ver.starts_with('.') {
                continue;
            }

            let Some(bin_dir) = resolve_homebrew_bin_dir(&ver_path, tool) else {
                continue;
            };

            let (clean_ver, rev) = split_homebrew_revision(&raw_ver);
            if clean_ver.is_empty() {
                continue;
            }

            let item = DiscoveredVersion {
                tool,
                version: clean_ver.clone(),
                root_path: ver_path,
                bin_dir,
                source: InstallSource::Homebrew,
                formula: Some(formula.clone()),
            };

            match found.get(&clean_ver) {
                Some((existing_rev, _)) if *existing_rev >= rev => {}
                _ => {
                    found.insert(clean_ver, (rev, item));
                }
            }
        }
    }

    found.into_values().map(|(_, item)| item).collect()
}

fn formula_matches_tool(formula: &str, tool: ToolId) -> bool {
    let matches_base_or_versioned = |base: &str| -> bool {
        if formula == base {
            return true;
        }
        if let Some(rest) = formula.strip_prefix(&format!("{base}@")) {
            return rest.chars().next().is_some_and(|c| c.is_ascii_digit());
        }
        false
    };

    match tool {
        ToolId::Php => matches_base_or_versioned("php"),
        ToolId::Node => matches_base_or_versioned("node"),
        ToolId::Pnpm => matches_base_or_versioned("pnpm"),
        ToolId::Python => matches_base_or_versioned("python"),
        ToolId::Postgres => {
            matches_base_or_versioned("postgresql") || matches_base_or_versioned("postgres")
        }
    }
}

fn resolve_homebrew_bin_dir(ver_path: &Path, tool: ToolId) -> Option<PathBuf> {
    if tool == ToolId::Python {
        // Homebrew python@3.x places unversioned `python`, `python3`, `pip`, `pip3` inside `libexec/bin`
        let libexec_bin = ver_path.join("libexec").join("bin");
        if libexec_bin.join("python3").exists() || libexec_bin.join("python").exists() {
            return Some(libexec_bin);
        }
    }

    let bin_dir = ver_path.join("bin");
    if !bin_dir.is_dir() {
        return None;
    }

    // Verify at least one expected primary executable exists in `bin/`
    let has_bin = tool
        .primary_binaries()
        .iter()
        .any(|b| bin_dir.join(b).exists());
    if has_bin { Some(bin_dir) } else { None }
}

/// Splits Homebrew revision suffixes like `"7.4.33_9"` into `("7.4.33", 9)`.
fn split_homebrew_revision(raw: &str) -> (String, u32) {
    if let Some((ver, rev_str)) = raw.rsplit_once('_')
        && !rev_str.is_empty()
        && rev_str.chars().all(|c| c.is_ascii_digit())
    {
        return (version::normalize(ver), rev_str.parse::<u32>().unwrap_or(0));
    }
    (version::normalize(raw), 0)
}

fn nvm_node_dirs() -> Vec<PathBuf> {
    let mut dirs = BTreeSet::new();
    if let Ok(nvm) = std::env::var("NVM_DIR") {
        let trimmed = nvm.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed).join("versions").join("node");
            if p.is_dir() {
                dirs.insert(p);
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        let p = home.join(".nvm").join("versions").join("node");
        if p.is_dir() {
            dirs.insert(p);
        }
    }
    dirs.into_iter().collect()
}

pub fn scan_nvm_dir(nvm_versions_dir: &Path) -> Vec<DiscoveredVersion> {
    let Ok(entries) = fs::read_dir(nvm_versions_dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let root_path = entry.path();
        if !root_path.is_dir() {
            continue;
        }
        let bin_dir = root_path.join("bin");
        if !bin_dir.join("node").exists() {
            continue;
        }
        let raw_name = entry.file_name().to_string_lossy().to_string();
        let ver = version::normalize(&raw_name);
        if ver.is_empty() {
            continue;
        }
        items.push(DiscoveredVersion {
            tool: ToolId::Node,
            version: ver,
            root_path,
            bin_dir,
            source: InstallSource::Nvm,
            formula: None,
        });
    }
    items
}

pub fn scan_postgres_app_dir(versions_dir: &Path) -> Vec<DiscoveredVersion> {
    let Ok(entries) = fs::read_dir(versions_dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        // Skip symlinks like `latest -> 17`
        if ft.is_symlink() || !ft.is_dir() {
            continue;
        }
        let root_path = entry.path();
        let bin_dir = root_path.join("bin");
        if !bin_dir.join("postgres").exists() && !bin_dir.join("psql").exists() {
            continue;
        }
        let ver = version::normalize(&entry.file_name().to_string_lossy());
        if ver.is_empty() || !ver.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            continue;
        }
        items.push(DiscoveredVersion {
            tool: ToolId::Postgres,
            version: ver,
            root_path,
            bin_dir,
            source: InstallSource::PostgresApp,
            formula: None,
        });
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_homebrew_discovery_php_python_node_postgres() {
        let dir = tempdir().unwrap();
        let cellar = dir.path();

        // PHP formulae (including revision suffix and unrelated php-cs-fixer)
        fs::create_dir_all(cellar.join("php/8.5.12/bin")).unwrap();
        fs::write(cellar.join("php/8.5.12/bin/php"), "").unwrap();

        fs::create_dir_all(cellar.join("php@8.4/8.4.23/bin")).unwrap();
        fs::write(cellar.join("php@8.4/8.4.23/bin/php"), "").unwrap();

        fs::create_dir_all(cellar.join("php@7.4/7.4.33_9/bin")).unwrap();
        fs::write(cellar.join("php@7.4/7.4.33_9/bin/php"), "").unwrap();

        fs::create_dir_all(cellar.join("php-cs-fixer/3.0.0/bin")).unwrap();
        fs::write(cellar.join("php-cs-fixer/3.0.0/bin/php"), "").unwrap();

        let phps = scan_homebrew_cellar(cellar, ToolId::Php);
        let php_vers: Vec<&str> = phps.iter().map(|v| v.version.as_str()).collect();
        assert_eq!(php_vers.len(), 3);
        assert!(php_vers.contains(&"8.5.12"));
        assert!(php_vers.contains(&"8.4.23"));
        assert!(php_vers.contains(&"7.4.33"));

        // Homebrew Python uses libexec/bin
        fs::create_dir_all(cellar.join("python@3.12/3.12.13_4/libexec/bin")).unwrap();
        fs::write(cellar.join("python@3.12/3.12.13_4/libexec/bin/python3"), "").unwrap();
        let pys = scan_homebrew_cellar(cellar, ToolId::Python);
        assert_eq!(pys.len(), 1);
        assert_eq!(pys[0].version, "3.12.13");
        assert!(pys[0].bin_dir.ends_with("libexec/bin"));
    }

    #[test]
    fn test_nvm_and_postgres_app_discovery() {
        let dir = tempdir().unwrap();

        let nvm = dir.path().join("nvm");
        fs::create_dir_all(nvm.join("v22.23.1/bin")).unwrap();
        fs::write(nvm.join("v22.23.1/bin/node"), "").unwrap();
        let nodes = scan_nvm_dir(&nvm);
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].version, "22.23.1");
        assert_eq!(nodes[0].source, InstallSource::Nvm);

        let pg = dir.path().join("pgapp");
        fs::create_dir_all(pg.join("17/bin")).unwrap();
        fs::write(pg.join("17/bin/psql"), "").unwrap();
        let pgs = scan_postgres_app_dir(&pg);
        assert_eq!(pgs.len(), 1);
        assert_eq!(pgs[0].version, "17");
        assert_eq!(pgs[0].source, InstallSource::PostgresApp);

        // NVM alias/default -> "22" resolves to 22.23.1
        let nvm_root = dir.path().join("nvm_root");
        fs::create_dir_all(nvm_root.join("alias")).unwrap();
        fs::write(nvm_root.join("alias/default"), "22\n").unwrap();
        let active_node = resolve_nvm_alias_in_root(&nvm_root, "default", &nodes, 0).unwrap();
        assert_eq!(active_node.version, "22.23.1");
        assert_eq!(active_node.source, InstallSource::Nvm);

        // Corepack cached pnpm (.mjs and .cjs) + lastKnownGood.json
        let cp_root = dir.path().join("corepack");
        fs::create_dir_all(cp_root.join("v1/pnpm/12.18.0/bin")).unwrap();
        fs::write(cp_root.join("v1/pnpm/12.18.0/bin/pnpm.mjs"), "").unwrap();
        fs::create_dir_all(cp_root.join("v1/pnpm/10.28.1/bin")).unwrap();
        fs::write(cp_root.join("v1/pnpm/10.28.1/bin/pnpm.cjs"), "").unwrap();
        fs::write(
            cp_root.join("lastKnownGood.json"),
            r#"{"pnpm": "12.18.0"}"#,
        )
        .unwrap();

        let pnpms = scan_corepack_pnpm_dir(&cp_root);
        assert_eq!(pnpms.len(), 2);
        let active_pnpm = detect_corepack_active_pnpm(&cp_root, &pnpms).unwrap();
        assert_eq!(active_pnpm.version, "12.18.0");
        assert_eq!(active_pnpm.source, InstallSource::Corepack);
    }
}
