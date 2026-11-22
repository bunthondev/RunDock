use crate::paths::AppPaths;
use crate::providers::ToolId;
use crate::version;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallSource {
    Managed,
    Homebrew,
    Nvm,
    Proto,
    Corepack,
    PostgresApp,
    System,
}

impl InstallSource {
    pub fn label(self) -> &'static str {
        match self {
            InstallSource::Managed => "ManageApps",
            InstallSource::Homebrew => "Homebrew",
            InstallSource::Nvm => "NVM",
            InstallSource::Proto => "Proto",
            InstallSource::Corepack => "Corepack",
            InstallSource::PostgresApp => "Postgres.app",
            InstallSource::System => "System",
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
/// with external system installs (Homebrew Cellar, NVM, Proto, Corepack, Postgres.app,
/// and standard local/system single-binary installs).
pub fn discover_all_installed(paths: &AppPaths, tool: ToolId) -> Vec<DiscoveredVersion> {
    let mut by_version: BTreeMap<String, DiscoveredVersion> = BTreeMap::new();

    // 1. ManageApps-managed versions (highest precedence)
    for item in scan_managed(paths, tool) {
        by_version.insert(item.version.clone(), item);
    }

    // 2. External system managers
    if paths.scan_external() {
        for cellar in homebrew_cellar_dirs() {
            for item in scan_homebrew_cellar(&cellar, tool) {
                by_version.entry(item.version.clone()).or_insert(item);
            }
        }

        match tool {
            ToolId::Node => {
                for nvm_dir in nvm_node_dirs() {
                    for item in scan_nvm_dir(&nvm_dir) {
                        by_version.entry(item.version.clone()).or_insert(item);
                    }
                }
            }
            ToolId::Bun => {
                for proto_root in proto_roots() {
                    for item in scan_proto_tool_dir(&proto_root, ToolId::Bun, "bun") {
                        by_version.entry(item.version.clone()).or_insert(item);
                    }
                }
                if let Some(home) = dirs::home_dir() {
                    let bun_bin = home.join(".bun/bin/bun");
                    if let Some(item) = probe_single_binary(&bun_bin, ToolId::Bun, &["--version"]) {
                        by_version.entry(item.version.clone()).or_insert(item);
                    }
                }
            }
            ToolId::Deno => {
                if let Some(home) = dirs::home_dir() {
                    let deno_bin = home.join(".deno/bin/deno");
                    if let Some(item) = probe_single_binary(&deno_bin, ToolId::Deno, &["--version"])
                    {
                        by_version.entry(item.version.clone()).or_insert(item);
                    }
                }
            }
            ToolId::Pnpm => {
                for cp_dir in corepack_dirs() {
                    for item in scan_corepack_tool_dir(&cp_dir, ToolId::Pnpm) {
                        by_version.entry(item.version.clone()).or_insert(item);
                    }
                }
            }
            ToolId::Yarn => {
                for cp_dir in corepack_dirs() {
                    for item in scan_corepack_tool_dir(&cp_dir, ToolId::Yarn) {
                        by_version.entry(item.version.clone()).or_insert(item);
                    }
                }
            }
            ToolId::Composer => {
                for candidate in [
                    PathBuf::from("/usr/local/bin/composer"),
                    PathBuf::from("/opt/homebrew/bin/composer"),
                ] {
                    if is_standalone_non_cellar(&candidate)
                        && let Some(item) = probe_composer_binary(&candidate)
                    {
                        by_version.entry(item.version.clone()).or_insert(item);
                    }
                }
            }
            ToolId::Uv => {
                if let Some(home) = dirs::home_dir() {
                    for rel in [".local/bin/uv", ".cargo/bin/uv"] {
                        let p = home.join(rel);
                        if is_standalone_non_cellar(&p)
                            && let Some(item) = probe_single_binary(&p, ToolId::Uv, &["--version"])
                        {
                            by_version.entry(item.version.clone()).or_insert(item);
                        }
                    }
                }
            }
            ToolId::Postgres => {
                let pg_app = Path::new("/Applications/Postgres.app/Contents/Versions");
                let pg_app_support = dirs::home_dir()
                    .map(|h| h.join("Library/Application Support/Postgres"));
                for item in scan_postgres_app_with_data(
                    pg_app,
                    pg_app_support.as_deref(),
                    paths,
                ) {
                    by_version.entry(item.version.clone()).or_insert(item);
                }
            }
            _ => {}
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

/// Detects which discovered version is currently active on the user's system.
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

    // 2. Manager-specific default pointers (works even with minimal macOS GUI PATH!)
    match tool {
        ToolId::Node => {
            if let Some(m) = detect_nvm_default_alias(discovered) {
                return Some(m);
            }
        }
        ToolId::Bun => {
            for proto_root in proto_roots() {
                if let Some(m) = detect_proto_active(&proto_root, "bun", discovered) {
                    return Some(m);
                }
            }
        }
        ToolId::Pnpm | ToolId::Yarn => {
            let key = tool.as_str();
            for cp_dir in corepack_dirs() {
                if let Some(m) = detect_corepack_active(&cp_dir, key, discovered) {
                    return Some(m);
                }
            }
        }
        ToolId::Java => {
            // Homebrew openjdk is keg-only, linked under /opt/homebrew/opt/openjdk/bin/java
            for opt_java in [
                "/opt/homebrew/opt/openjdk/bin/java",
                "/usr/local/opt/openjdk/bin/java",
            ] {
                let p = Path::new(opt_java);
                if p.exists()
                    && let Some(m) = match_binary_to_discovered(p, discovered)
                {
                    return Some(m);
                }
            }
        }
        _ => {}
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

    // 5. Single standalone System install (e.g. ~/.local/bin/uv or /usr/local/bin/composer)
    if discovered.len() == 1 && discovered[0].source == InstallSource::System {
        let only = &discovered[0];
        return Some(ActiveSystemVersion {
            version: only.version.clone(),
            source: only.source,
            bin_dir: only.bin_dir.clone(),
        });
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
            && (canon_exe == canon_root || canon_exe.starts_with(&canon_root))
        {
            return Some(ActiveSystemVersion {
                version: item.version.clone(),
                source: item.source,
                bin_dir: item.bin_dir.clone(),
            });
        }
        if let Ok(canon_bin) = fs::canonicalize(&item.bin_dir)
            && canon_exe.starts_with(&canon_bin)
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

fn is_standalone_non_cellar(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let s = canon.to_string_lossy();
    !s.contains("/Cellar/") && !s.contains("/.manage-apps/")
}

fn probe_single_binary(
    exe: &Path,
    tool: ToolId,
    args: &[&str],
) -> Option<DiscoveredVersion> {
    if !exe.is_file() {
        return None;
    }
    let output = Command::new(exe).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let ver = extract_first_semver(&text)?;
    let bin_dir = exe.parent()?.to_path_buf();
    Some(DiscoveredVersion {
        tool,
        version: ver,
        root_path: exe.to_path_buf(),
        bin_dir,
        source: InstallSource::System,
        formula: None,
    })
}

fn probe_composer_binary(exe: &Path) -> Option<DiscoveredVersion> {
    if !exe.is_file() {
        return None;
    }
    // Fast pure-Rust scan for Composer PHAR `const VERSION = 'x.y.z';` (avoids spawning PHP)
    if let Ok(bytes) = fs::read(exe)
        && let Some(ver) = extract_composer_phar_version(&bytes)
    {
        return Some(DiscoveredVersion {
            tool: ToolId::Composer,
            version: ver,
            root_path: exe.to_path_buf(),
            bin_dir: exe.parent()?.to_path_buf(),
            source: InstallSource::System,
            formula: None,
        });
    }
    // Fallback to running `composer --version --no-ansi`
    let output = Command::new(exe)
        .args(["--version", "--no-ansi"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let ver = extract_first_semver(&text)?;
    Some(DiscoveredVersion {
        tool: ToolId::Composer,
        version: ver,
        root_path: exe.to_path_buf(),
        bin_dir: exe.parent()?.to_path_buf(),
        source: InstallSource::System,
        formula: None,
    })
}

fn extract_composer_phar_version(bytes: &[u8]) -> Option<String> {
    let needle = b"const VERSION = '";
    let pos = bytes
        .windows(needle.len())
        .position(|w| w == needle)?;
    let rest = &bytes[pos + needle.len()..];
    let end = rest.iter().position(|&b| b == b'\'')?;
    let raw = std::str::from_utf8(&rest[..end]).ok()?;
    let cleaned = version::normalize(raw);
    if cleaned.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        Some(cleaned)
    } else {
        None
    }
}

fn extract_first_semver(text: &str) -> Option<String> {
    for token in text.split_whitespace() {
        let cleaned = token
            .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.')
            .trim_start_matches(['v', 'V']);
        let parts: Vec<&str> = cleaned.split('.').collect();
        if parts.len() >= 2
            && parts.len() <= 4
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        {
            return Some(cleaned.to_string());
        }
    }
    None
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

pub fn scan_homebrew_cellar(cellar: &Path, tool: ToolId) -> Vec<DiscoveredVersion> {
    let Ok(entries) = fs::read_dir(cellar) else {
        return Vec::new();
    };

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
    let matches_base = |base: &str| -> bool {
        if formula == base {
            return true;
        }
        if let Some(rest) = formula.strip_prefix(&format!("{base}@")) {
            return rest.chars().next().is_some_and(|c| c.is_ascii_digit());
        }
        false
    };

    match tool {
        ToolId::Node => matches_base("node"),
        ToolId::Python => matches_base("python"),
        ToolId::Php => matches_base("php"),
        ToolId::Go => matches_base("go"),
        ToolId::Bun => matches_base("bun"),
        ToolId::Deno => matches_base("deno"),
        ToolId::Java => matches_base("openjdk"),
        ToolId::Pnpm => matches_base("pnpm"),
        ToolId::Yarn => matches_base("yarn"),
        ToolId::Composer => matches_base("composer"),
        ToolId::Uv => matches_base("uv"),
        ToolId::Postgres => matches_base("postgresql") || matches_base("postgres"),
        ToolId::Caddy => matches_base("caddy"),
        ToolId::Mailpit => matches_base("mailpit"),
        ToolId::Nginx => matches_base("nginx"),
    }
}

fn resolve_homebrew_bin_dir(ver_path: &Path, tool: ToolId) -> Option<PathBuf> {
    if tool == ToolId::Python {
        let libexec_bin = ver_path.join("libexec").join("bin");
        if libexec_bin.join("python3").exists() || libexec_bin.join("python").exists() {
            return Some(libexec_bin);
        }
    }

    if tool == ToolId::Java {
        let jdk_bin = ver_path.join("libexec/openjdk.jdk/Contents/Home/bin");
        if jdk_bin.join("java").exists() {
            return Some(jdk_bin);
        }
    }

    let bin_dir = ver_path.join("bin");
    if !bin_dir.is_dir() {
        return None;
    }

    let has_bin = tool
        .primary_binaries()
        .iter()
        .any(|b| bin_dir.join(b).exists());
    if has_bin { Some(bin_dir) } else { None }
}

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

    if target == "node" || target == "stable" {
        return pick_by_source("latest", InstallSource::Nvm, discovered);
    }
    if target.starts_with("lts/") {
        let lts_name = target.trim_start_matches("lts/");
        let lts_file = nvm_root.join("alias").join("lts").join(lts_name);
        if lts_file.is_file() {
            return resolve_nvm_alias_in_root(
                nvm_root,
                &format!("lts/{lts_name}"),
                discovered,
                depth + 1,
            );
        }
    }
    let nested = nvm_root.join("alias").join(target);
    if nested.is_file() {
        return resolve_nvm_alias_in_root(nvm_root, target, discovered, depth + 1);
    }

    pick_by_source(target, InstallSource::Nvm, discovered)
}

fn proto_roots() -> Vec<PathBuf> {
    let mut dirs = BTreeSet::new();
    if let Ok(home) = std::env::var("PROTO_HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_dir() {
                dirs.insert(p);
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        let p = home.join(".proto");
        if p.is_dir() {
            dirs.insert(p);
        }
    }
    dirs.into_iter().collect()
}

pub fn scan_proto_tool_dir(
    proto_root: &Path,
    tool: ToolId,
    proto_name: &str,
) -> Vec<DiscoveredVersion> {
    let dir = proto_root.join("tools").join(proto_name);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let primary = tool.primary_binaries()[0];
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let root_path = entry.path();
        if !root_path.is_dir() {
            continue;
        }
        let bin_dir = if root_path.join("bin").join(primary).exists() {
            root_path.join("bin")
        } else if root_path.join(primary).exists() {
            root_path.clone()
        } else {
            continue;
        };
        let ver = version::normalize(&entry.file_name().to_string_lossy());
        if ver.is_empty() || !ver.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            continue;
        }
        items.push(DiscoveredVersion {
            tool,
            version: ver,
            root_path,
            bin_dir,
            source: InstallSource::Proto,
            formula: None,
        });
    }
    items
}

pub fn detect_proto_active(
    proto_root: &Path,
    proto_name: &str,
    discovered: &[DiscoveredVersion],
) -> Option<ActiveSystemVersion> {
    let prototools = proto_root.join(".prototools");
    let raw = fs::read_to_string(&prototools).ok()?;
    for line in raw.lines() {
        let clean = line.split('#').next().unwrap_or("").trim();
        if let Some((k, v)) = clean.split_once('=')
            && k.trim() == proto_name
        {
            let ver = v.trim().trim_matches('"').trim_matches('\'');
            return pick_by_source(ver, InstallSource::Proto, discovered);
        }
    }
    None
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

pub fn scan_corepack_tool_dir(corepack_root: &Path, tool: ToolId) -> Vec<DiscoveredVersion> {
    let tool_dir = corepack_root.join("v1").join(tool.as_str());
    let Ok(entries) = fs::read_dir(&tool_dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let root_path = entry.path();
        if !root_path.is_dir() {
            continue;
        }

        let bin_dir = match tool {
            ToolId::Pnpm => {
                let b = root_path.join("bin");
                if b.join("pnpm.mjs").is_file()
                    || b.join("pnpm.cjs").is_file()
                    || b.join("pnpm").is_file()
                {
                    b
                } else {
                    continue;
                }
            }
            ToolId::Yarn => {
                let b = root_path.join("bin");
                if b.join("yarn.js").is_file() || b.join("yarn").is_file() {
                    b
                } else if root_path.join("yarn.js").is_file() {
                    root_path.clone()
                } else {
                    continue;
                }
            }
            _ => continue,
        };

        let ver = version::normalize(&entry.file_name().to_string_lossy());
        if ver.is_empty() {
            continue;
        }
        items.push(DiscoveredVersion {
            tool,
            version: ver,
            root_path,
            bin_dir,
            source: InstallSource::Corepack,
            formula: None,
        });
    }
    items
}

pub fn detect_corepack_active(
    corepack_root: &Path,
    key: &str,
    discovered: &[DiscoveredVersion],
) -> Option<ActiveSystemVersion> {
    let lkg = corepack_root.join("lastKnownGood.json");
    let raw = fs::read_to_string(&lkg).ok()?;
    let json: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let ver = version::normalize(json.get(key)?.as_str()?);
    let item = discovered.iter().find(|d| d.version == ver)?;
    Some(ActiveSystemVersion {
        version: item.version.clone(),
        source: item.source,
        bin_dir: item.bin_dir.clone(),
    })
}

pub fn scan_postgres_app_dir(versions_dir: &Path) -> Vec<DiscoveredVersion> {
    scan_postgres_app_filtered(versions_dir, None, None)
}

/// Scans `/Applications/Postgres.app/Contents/Versions`.
/// Because Postgres.app bundles 5-6 binaries inside the `.app` even when the user only
/// created 1-2 clusters (e.g. `var-15`, `var-16`), we filter to the versions that have
/// an initialized cluster in `~/Library/Application Support/Postgres/var-<ver>` or
/// `~/.manage-apps/data/postgres/<ver>` whenever any initialized cluster exists.
pub fn scan_postgres_app_with_data(
    versions_dir: &Path,
    app_support_dir: Option<&Path>,
    paths: &AppPaths,
) -> Vec<DiscoveredVersion> {
    let mut active_versions = BTreeSet::new();

    if let Some(support) = app_support_dir
        && let Ok(entries) = fs::read_dir(support)
    {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(ver) = name.strip_prefix("var-")
                && entry.path().join("PG_VERSION").is_file()
            {
                active_versions.insert(ver.to_string());
            }
        }
    }

    let managed_pg_data = paths.data_dir().join("postgres");
    if let Ok(entries) = fs::read_dir(&managed_pg_data) {
        for entry in entries.flatten() {
            if entry.path().join("PG_VERSION").is_file() {
                active_versions.insert(entry.file_name().to_string_lossy().to_string());
            }
        }
    }

    let filter = if active_versions.is_empty() {
        None
    } else {
        Some(&active_versions)
    };
    scan_postgres_app_filtered(versions_dir, filter, None)
}

fn scan_postgres_app_filtered(
    versions_dir: &Path,
    only_versions: Option<&BTreeSet<String>>,
    _unused: Option<()>,
) -> Vec<DiscoveredVersion> {
    let Ok(entries) = fs::read_dir(versions_dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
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
        if let Some(allowed) = only_versions
            && !allowed.contains(&ver)
        {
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

pub fn detect_postgres_app_latest(
    latest_link: &Path,
    discovered: &[DiscoveredVersion],
) -> Option<ActiveSystemVersion> {
    if let Ok(target) = fs::read_link(latest_link)
        && let Some(ver) = target
            .file_name()
            .and_then(|n| n.to_str())
            .map(version::normalize)
        && let Some(item) = discovered
            .iter()
            .find(|d| d.source == InstallSource::PostgresApp && d.version == ver)
    {
        return Some(ActiveSystemVersion {
            version: item.version.clone(),
            source: item.source,
            bin_dir: item.bin_dir.clone(),
        });
    }
    // Fall back to highest discovered Postgres.app initialized version (e.g. 16 when 15 & 16 are initialized)
    let item = discovered
        .iter()
        .find(|d| d.source == InstallSource::PostgresApp)?;
    Some(ActiveSystemVersion {
        version: item.version.clone(),
        source: item.source,
        bin_dir: item.bin_dir.clone(),
    })
}

fn pick_by_source(
    query: &str,
    source: InstallSource,
    discovered: &[DiscoveredVersion],
) -> Option<ActiveSystemVersion> {
    let filtered: Vec<&DiscoveredVersion> =
        discovered.iter().filter(|d| d.source == source).collect();
    let candidates: Vec<String> = filtered.iter().map(|d| d.version.clone()).collect();
    let matched = version::resolve_best(&candidates, query)?;
    let item = filtered.into_iter().find(|d| d.version == matched)?;
    Some(ActiveSystemVersion {
        version: item.version.clone(),
        source: item.source,
        bin_dir: item.bin_dir.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_homebrew_discovery_php_python_node_go_java_deno() {
        let dir = tempdir().unwrap();
        let cellar = dir.path();

        fs::create_dir_all(cellar.join("php/8.5.12/bin")).unwrap();
        fs::write(cellar.join("php/8.5.12/bin/php"), "").unwrap();
        fs::create_dir_all(cellar.join("php@8.4/8.4.23/bin")).unwrap();
        fs::write(cellar.join("php@8.4/8.4.23/bin/php"), "").unwrap();
        fs::create_dir_all(cellar.join("php@7.4/7.4.33_9/bin")).unwrap();
        fs::write(cellar.join("php@7.4/7.4.33_9/bin/php"), "").unwrap();
        fs::create_dir_all(cellar.join("php-cs-fixer/3.0.0/bin")).unwrap();
        fs::write(cellar.join("php-cs-fixer/3.0.0/bin/php"), "").unwrap();

        let phps = scan_homebrew_cellar(cellar, ToolId::Php);
        assert_eq!(phps.len(), 3);

        fs::create_dir_all(cellar.join("python@3.12/3.12.13_4/libexec/bin")).unwrap();
        fs::write(cellar.join("python@3.12/3.12.13_4/libexec/bin/python3"), "").unwrap();
        let pys = scan_homebrew_cellar(cellar, ToolId::Python);
        assert_eq!(pys.len(), 1);
        assert!(pys[0].bin_dir.ends_with("libexec/bin"));

        fs::create_dir_all(cellar.join("openjdk@17/17.0.21/libexec/openjdk.jdk/Contents/Home/bin"))
            .unwrap();
        fs::write(
            cellar.join("openjdk@17/17.0.21/libexec/openjdk.jdk/Contents/Home/bin/java"),
            "",
        )
        .unwrap();
        let javas = scan_homebrew_cellar(cellar, ToolId::Java);
        assert_eq!(javas.len(), 1);
        assert_eq!(javas[0].version, "17.0.21");

        fs::create_dir_all(cellar.join("go/1.26.3/bin")).unwrap();
        fs::write(cellar.join("go/1.26.3/bin/go"), "").unwrap();
        assert_eq!(scan_homebrew_cellar(cellar, ToolId::Go).len(), 1);
    }

    #[test]
    fn test_nvm_proto_corepack_and_postgres_app_discovery() {
        let dir = tempdir().unwrap();

        let nvm = dir.path().join("nvm");
        fs::create_dir_all(nvm.join("v22.23.1/bin")).unwrap();
        fs::write(nvm.join("v22.23.1/bin/node"), "").unwrap();
        let nodes = scan_nvm_dir(&nvm);
        assert_eq!(nodes.len(), 1);

        let nvm_root = dir.path().join("nvm_root");
        fs::create_dir_all(nvm_root.join("alias")).unwrap();
        fs::write(nvm_root.join("alias/default"), "22\n").unwrap();
        assert_eq!(
            resolve_nvm_alias_in_root(&nvm_root, "default", &nodes, 0)
                .unwrap()
                .version,
            "22.23.1"
        );

        let proto = dir.path().join("proto");
        fs::create_dir_all(proto.join("tools/bun/1.3.14")).unwrap();
        fs::write(proto.join("tools/bun/1.3.14/bun"), "").unwrap();
        fs::write(proto.join(".prototools"), "bun = \"1.3.14\"\n").unwrap();
        let buns = scan_proto_tool_dir(&proto, ToolId::Bun, "bun");
        assert_eq!(buns.len(), 1);
        assert_eq!(
            detect_proto_active(&proto, "bun", &buns).unwrap().version,
            "1.3.14"
        );

        let cp = dir.path().join("corepack");
        fs::create_dir_all(cp.join("v1/pnpm/12.18.0/bin")).unwrap();
        fs::write(cp.join("v1/pnpm/12.18.0/bin/pnpm.mjs"), "").unwrap();
        fs::create_dir_all(cp.join("v1/yarn/4.15.0")).unwrap();
        fs::write(cp.join("v1/yarn/4.15.0/yarn.js"), "").unwrap();
        fs::write(
            cp.join("lastKnownGood.json"),
            r#"{"pnpm": "12.18.0", "yarn": "4.15.0"}"#,
        )
        .unwrap();
        let pnpms = scan_corepack_tool_dir(&cp, ToolId::Pnpm);
        let yarns = scan_corepack_tool_dir(&cp, ToolId::Yarn);
        assert_eq!(detect_corepack_active(&cp, "pnpm", &pnpms).unwrap().version, "12.18.0");
        assert_eq!(detect_corepack_active(&cp, "yarn", &yarns).unwrap().version, "4.15.0");
    }
}
