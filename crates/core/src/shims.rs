use crate::config::GlobalConfig;
use crate::error::{Error, Result};
use crate::paths::AppPaths;
use crate::providers::ToolId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Maps a shimmed executable name back to the owning `ToolId`.
pub fn tool_for_binary(bin_name: &str) -> Option<ToolId> {
    let clean = bin_name.strip_suffix(".exe").unwrap_or(bin_name);
    for tool in ToolId::all() {
        if tool.primary_binaries().contains(&clean) {
            return Some(*tool);
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct ResolvedCommand {
    pub program: PathBuf,
    pub prefix_args: Vec<String>,
    pub extra_path_dirs: Vec<PathBuf>,
}

/// Zero-overhead synchronous binary resolution for shim invocation (no HTTP client, no Tokio).
pub fn resolve_binary_fast(paths: &AppPaths, bin_name: &str, cwd: &Path) -> Result<(PathBuf, PathBuf)> {
    let tool = tool_for_binary(bin_name)
        .ok_or_else(|| Error::Other(format!("unknown shimmed binary '{bin_name}'")))?;

    let config = GlobalConfig::load(paths)?;
    let requested = crate::config::resolve_project_version(cwd, tool)
        .map(|r| r.version)
        .or_else(|| config.default_version(tool).map(String::from));

    let (version, bin_dir) = match requested {
        Some(req) => {
            let discovered =
                crate::discovery::find_installed(paths, tool, &req).ok_or_else(|| {
                    Error::VersionNotInstalled {
                        tool: tool.to_string(),
                        version: req,
                    }
                })?;
            (discovered.version, discovered.bin_dir)
        }
        None => {
            let all = crate::discovery::discover_all_installed(paths, tool);
            if let Some(sys) = crate::discovery::detect_system_active(paths, tool, &all) {
                (sys.version, sys.bin_dir)
            } else {
                return Err(Error::NoActiveVersion {
                    tool: tool.to_string(),
                });
            }
        }
    };

    let exe = bin_dir.join(bin_name);
    if exe.exists() {
        return Ok((exe, bin_dir));
    }

    // Corepack / Berry JS entrypoints (`pnpm.mjs`, `pnpm.cjs`, `yarn.js`)
    if tool == ToolId::Pnpm && bin_name == "pnpm" {
        for script in ["pnpm.mjs", "pnpm.cjs"] {
            let candidate = bin_dir.join(script);
            if candidate.is_file() {
                return Ok((candidate, bin_dir));
            }
        }
    }
    if tool == ToolId::Yarn && bin_name == "yarn" {
        let candidate = bin_dir.join("yarn.js");
        if candidate.is_file() {
            return Ok((candidate, bin_dir));
        }
    }
    // Homebrew Python: `libexec/bin` holds unversioned names (`python`, `pip`),
    // while `bin` holds `python3`, `pip3`, etc.
    if tool == ToolId::Python && bin_dir.ends_with("libexec/bin") {
        if let Some(ver_dir) = bin_dir.parent().and_then(|p| p.parent()) {
            let sibling_bin = ver_dir.join("bin");
            let candidate = sibling_bin.join(bin_name);
            if candidate.exists() {
                return Ok((candidate, sibling_bin));
            }
        }
    }
    // Proto Bun places `bun` directly in version dir; handle `bunx` -> `bun x` fallback if needed
    if tool == ToolId::Bun && bin_name == "bunx" {
        let bun_exe = bin_dir.join("bun");
        if bun_exe.exists() {
            return Ok((bun_exe, bin_dir));
        }
    }

    Err(Error::Other(format!(
        "binary '{bin_name}' not found in {} {}",
        tool.display_name(),
        version
    )))
}

/// Resolves the executable + optional prefix arguments (e.g. `node <pnpm.mjs>` or `node <yarn.js>`).
pub fn resolve_command_fast(
    paths: &AppPaths,
    bin_name: &str,
    cwd: &Path,
) -> Result<ResolvedCommand> {
    let (target, bin_dir) = resolve_binary_fast(paths, bin_name, cwd)?;

    if target
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext == "js" || ext == "mjs" || ext == "cjs")
    {
        let mut extra_path_dirs = vec![bin_dir];
        let node_prog = match resolve_binary_fast(paths, "node", cwd) {
            Ok((node_exe, node_bin)) => {
                extra_path_dirs.insert(0, node_bin);
                node_exe
            }
            Err(_) => PathBuf::from("node"),
        };
        return Ok(ResolvedCommand {
            program: node_prog,
            prefix_args: vec![target.to_string_lossy().to_string()],
            extra_path_dirs,
        });
    }

    // If `bunx` fell back to `bun` binary directly, invoke `bun x ...`
    if bin_name == "bunx"
        && target.file_name().and_then(|n| n.to_str()) == Some("bun")
    {
        return Ok(ResolvedCommand {
            program: target,
            prefix_args: vec!["x".to_string()],
            extra_path_dirs: vec![bin_dir],
        });
    }

    Ok(ResolvedCommand {
        program: target,
        prefix_args: Vec::new(),
        extra_path_dirs: vec![bin_dir],
    })
}

/// Rebuilds `~/.rundock/active/<tool>` symlinks (pointing directly to the active
/// version's `bin_dir`) and all shims in `~/.rundock/shims/`.
pub fn rebuild_all_shims(paths: &AppPaths, config: &GlobalConfig) -> Result<Vec<String>> {
    paths.ensure_layout()?;

    // 1. Update active symlinks for global defaults (falling back to detected system active
    //    so adding `~/.rundock/shims` to PATH never breaks existing Homebrew/NVM setups)
    for tool in ToolId::all() {
        let link_path = paths.active_tool_link(*tool);
        remove_link_or_file(&link_path)?;

        let active_bin_dir = if let Some(ver) = config.default_version(*tool) {
            crate::discovery::find_installed(paths, *tool, ver).map(|f| f.bin_dir)
        } else {
            let all = crate::discovery::discover_all_installed(paths, *tool);
            crate::discovery::detect_system_active(paths, *tool, &all).map(|s| s.bin_dir)
        };

        if let Some(bin_dir) = active_bin_dir
            && bin_dir.is_dir()
        {
            create_dir_symlink(&bin_dir, &link_path)?;
        }
    }

    // 2. Collect all binaries to shim across all tools that have any installed or discovered version
    let mut binaries: BTreeSet<(String, ToolId)> = BTreeSet::new();
    for tool in ToolId::all() {
        let has_any = !crate::discovery::discover_all_installed(paths, *tool).is_empty();
        if has_any {
            for &bin in tool.primary_binaries() {
                binaries.insert((bin.to_string(), *tool));
            }
        }
    }

    // 3. Remove stale shims
    let shims_dir = paths.shims_dir();
    let expected_names: BTreeSet<String> = binaries.iter().map(|(b, _)| b.clone()).collect();
    if let Ok(entries) = fs::read_dir(&shims_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !expected_names.contains(&name) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    // 4. Write fast dual-mode shims (uses CLI binary for per-project resolution when available,
    //    and falls back directly to `~/.rundock/active/<tool>/bin/<bin>` otherwise).
    let mut created = Vec::new();
    for (bin_name, tool) in &binaries {
        write_shim(paths, bin_name, *tool)?;
        created.push(bin_name.clone());
    }

    Ok(created)
}

#[cfg(unix)]
fn write_shim(paths: &AppPaths, bin_name: &str, tool: ToolId) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let shim_path = paths.shims_dir().join(bin_name);
    let root = paths.root().to_string_lossy();
    let tool_str = tool.as_str();

    let fallback_extra = if tool == ToolId::Pnpm && bin_name == "pnpm" {
        r#"if [ -f "$ACTIVE_BIN/pnpm.mjs" ]; then
  exec node "$ACTIVE_BIN/pnpm.mjs" "$@"
fi
if [ -f "$ACTIVE_BIN/pnpm.cjs" ]; then
  exec node "$ACTIVE_BIN/pnpm.cjs" "$@"
fi
"#
    } else if tool == ToolId::Yarn && bin_name == "yarn" {
        r#"if [ -f "$ACTIVE_BIN/yarn.js" ]; then
  exec node "$ACTIVE_BIN/yarn.js" "$@"
fi
"#
    } else {
        ""
    };

    let script = format!(
        r#"#!/bin/sh
# Auto-generated shim by rundock. Do not edit manually.
RUNDOCK_ROOT="${{RUNDOCK_HOME:-{root}}}"
if [ -x "$RUNDOCK_ROOT/bin/rundock" ]; then
  exec "$RUNDOCK_ROOT/bin/rundock" __shim "{bin_name}" "$@"
fi
ACTIVE_BIN="$RUNDOCK_ROOT/active/{tool_str}"
if [ -x "$ACTIVE_BIN/{bin_name}" ]; then
  export PATH="$ACTIVE_BIN:$PATH"
  exec "$ACTIVE_BIN/{bin_name}" "$@"
fi
{fallback_extra}echo "rundock: no active version for {tool_str} (command '{bin_name}')." >&2
echo "Run 'rundock use {tool_str} <version>' or select one in the RunDock app." >&2
exit 127
"#
    );

    fs::write(&shim_path, script).map_err(|source| Error::IoPath {
        path: shim_path.clone(),
        source,
    })?;
    let mut perms = fs::metadata(&shim_path)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&shim_path, perms)?;
    Ok(())
}

#[cfg(windows)]
fn write_shim(paths: &AppPaths, bin_name: &str, tool: ToolId) -> Result<()> {
    let shim_path = paths.shims_dir().join(format!("{bin_name}.cmd"));
    let root = paths.root().to_string_lossy();
    let tool_str = tool.as_str();
    let script = format!(
        "@echo off\r\n\"{root}\\bin\\rundock.exe\" __shim \"{bin_name}\" %*\r\n"
    );
    let _ = tool_str;
    fs::write(&shim_path, script)?;
    Ok(())
}

fn remove_link_or_file(path: &Path) -> Result<()> {
    if path.symlink_metadata().is_ok() {
        if path.is_dir() && !path.is_symlink() {
            fs::remove_dir_all(path)?;
        } else {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn create_dir_symlink(target: &Path, link: &Path) -> Result<()> {
    std::os::unix::fs::symlink(target, link).map_err(|source| Error::IoPath {
        path: link.to_path_buf(),
        source,
    })
}

#[cfg(windows)]
fn create_dir_symlink(target: &Path, link: &Path) -> Result<()> {
    std::os::windows::fs::symlink_dir(target, link).map_err(|source| Error::IoPath {
        path: link.to_path_buf(),
        source,
    })
}

/// Copies the `rundock` CLI executable into `~/.rundock/bin/rundock`.
pub fn install_cli_binary(paths: &AppPaths, source_binary: &Path) -> Result<PathBuf> {
    paths.ensure_layout()?;
    let dest = paths.cli_binary();
    if source_binary.canonicalize().ok() != dest.canonicalize().ok() {
        fs::copy(source_binary, &dest).map_err(|source| Error::IoPath {
            path: dest.clone(),
            source,
        })?;
        crate::download::set_executable(&dest)?;
    }
    Ok(dest)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShellSnippet {
    pub shell: String,
    pub rc_file: String,
    pub snippet: String,
}

pub fn shell_init_snippets(paths: &AppPaths) -> Vec<ShellSnippet> {
    let shims = paths.shims_dir().to_string_lossy().to_string();
    let bin = paths.bin_dir().to_string_lossy().to_string();

    vec![
        ShellSnippet {
            shell: "zsh".into(),
            rc_file: "~/.zshrc".into(),
            snippet: format!(
                "# RunDock\nexport PATH=\"{shims}:{bin}:$PATH\""
            ),
        },
        ShellSnippet {
            shell: "bash".into(),
            rc_file: "~/.bashrc".into(),
            snippet: format!(
                "# RunDock\nexport PATH=\"{shims}:{bin}:$PATH\""
            ),
        },
        ShellSnippet {
            shell: "fish".into(),
            rc_file: "~/.config/fish/config.fish".into(),
            snippet: format!(
                "# RunDock\nfish_add_path -p \"{shims}\" \"{bin}\""
            ),
        },
    ]
}

pub fn is_shims_on_path(paths: &AppPaths) -> bool {
    let shims = paths.shims_dir();
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|p| p == shims)
}

/// Inspects standard shell rc files (`~/.zshrc`, `~/.zprofile`, `~/.bashrc`,
/// `~/.bash_profile`, `~/.config/fish/config.fish`) to see if RunDock shims
/// are already configured — useful when the desktop GUI was launched without
/// inheriting interactive shell `PATH`.
pub fn detect_configured_shell_files(paths: &AppPaths) -> Vec<String> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let shims_str = paths.shims_dir().to_string_lossy().to_string();
    let candidates = [
        ("~/.zshrc", home.join(".zshrc")),
        ("~/.zprofile", home.join(".zprofile")),
        ("~/.bashrc", home.join(".bashrc")),
        ("~/.bash_profile", home.join(".bash_profile")),
        (
            "~/.config/fish/config.fish",
            home.join(".config/fish/config.fish"),
        ),
    ];

    let mut configured = Vec::new();
    for (display, path) in candidates {
        if let Ok(content) = fs::read_to_string(&path)
            && (content.contains("# >>> rundock initialize >>>")
                || content.contains(&shims_str)
                || content.contains(".rundock/shims"))
        {
            configured.push(display.to_string());
        }
    }
    configured
}

/// Appends the PATH export block to `~/.zshrc` (idempotently) on macOS/Unix.
pub fn configure_zshrc(paths: &AppPaths) -> Result<PathBuf> {
    let home = dirs::home_dir()
        .ok_or_else(|| Error::Other("could not determine home directory".into()))?;
    let zshrc = home.join(".zshrc");
    let marker = "# >>> rundock initialize >>>";
    let end_marker = "# <<< rundock initialize <<<";

    let shims_path = paths.shims_dir();
    let bin_path = paths.bin_dir();
    let shims = shims_path.to_string_lossy();
    let bin = bin_path.to_string_lossy();
    let block = format!(
        "\n{marker}\nexport PATH=\"{shims}:{bin}:$PATH\"\n{end_marker}\n"
    );

    let existing = if zshrc.exists() {
        fs::read_to_string(&zshrc).map_err(|source| Error::IoPath {
            path: zshrc.clone(),
            source,
        })?
    } else {
        String::new()
    };

    if existing.contains(marker) {
        return Ok(zshrc);
    }

    // Migrate legacy ManageApps init block cleanly if present
    let legacy_start = "# >>> manage-apps initialize >>>";
    let legacy_end = "# <<< manage-apps initialize <<<";
    let updated = if let (Some(s), Some(e)) = (existing.find(legacy_start), existing.find(legacy_end))
        && e > s
    {
        let mut out = String::new();
        out.push_str(existing[..s].trim_end());
        out.push_str(&block);
        let after = &existing[e + legacy_end.len()..];
        if !after.trim().is_empty() {
            out.push_str(after);
        }
        out
    } else {
        let mut out = existing;
        out.push_str(&block);
        out
    };

    fs::write(&zshrc, updated).map_err(|source| Error::IoPath {
        path: zshrc.clone(),
        source,
    })?;
    Ok(zshrc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ProjectConfig;
    use tempfile::tempdir;

    #[test]
    fn test_shim_generation_and_fast_resolution() {
        let root = tempdir().unwrap();
        let paths = AppPaths::from_root(root.path());
        paths.ensure_layout().unwrap();

        // Simulate two installed Node versions
        for ver in ["20.18.0", "22.14.0"] {
            let bin_dir = paths.version_bin_dir(ToolId::Node, ver);
            fs::create_dir_all(&bin_dir).unwrap();
            fs::write(bin_dir.join("node"), "#!/bin/sh\necho ok\n").unwrap();
        }

        let mut cfg = GlobalConfig::default();
        cfg.set_default(ToolId::Node, "22.14.0".into());
        cfg.save(&paths).unwrap();

        let shims = rebuild_all_shims(&paths, &cfg).unwrap();
        assert!(shims.contains(&"node".to_string()));
        assert!(paths.shims_dir().join("node").is_file());

        // Outside project -> resolves global 22.14.0
        let outside = tempdir().unwrap();
        let (exe_global, _) = resolve_binary_fast(&paths, "node", outside.path()).unwrap();
        assert!(exe_global.to_string_lossy().contains("22.14.0"));

        // Inside project pinning Node 20 -> resolves 20.18.0
        let proj = tempdir().unwrap();
        let mut pcfg = ProjectConfig::default();
        pcfg.tools.insert(ToolId::Node, "20".into());
        pcfg.save_to_dir(proj.path()).unwrap();

        let (exe_local, _) = resolve_binary_fast(&paths, "node", proj.path()).unwrap();
        assert!(exe_local.to_string_lossy().contains("20.18.0"));
    }
}
