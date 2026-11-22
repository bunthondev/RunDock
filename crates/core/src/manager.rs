use crate::config::{
    GlobalConfig, ProjectConfig, ProjectEntry, ResolvedSource, SetupSnapshot,
    inspect_directory_pins, resolve_project_version,
};
use crate::download::{
    DownloadProgress, build_http_client, commit_staging, download_file, unpack_to_staging,
};
use crate::error::{Error, Result};
use crate::paths::AppPaths;
use crate::platform::Platform;
use crate::ports::{self, ListeningPort};
use crate::postgres::{self, PostgresServiceStatus};
use crate::providers::{
    InstalledVersion, RemoteVersion, ToolId, ToolMetadata, provider_for,
};
use crate::services::{self, LocalServiceStatus};
use crate::shims::{self, ShellSnippet};
use crate::version;
use chrono::{DateTime, Duration, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const REMOTE_CACHE_TTL_MINUTES: i64 = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RemoteCacheEntry {
    fetched_at: DateTime<Utc>,
    platform: Platform,
    versions: Vec<RemoteVersion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallProgress {
    pub tool: ToolId,
    pub version: String,
    pub stage: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveToolStatus {
    pub tool: ToolId,
    pub active_version: Option<String>,
    pub requested_version: Option<String>,
    pub source: String,
    pub source_path: Option<String>,
    pub is_installed: bool,
    pub binary_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolOverview {
    pub metadata: ToolMetadata,
    pub installed: Vec<InstalledVersion>,
    pub global_default: Option<String>,
    pub active_version: Option<String>,
    pub active_source: Option<String>,
    pub postgres_services: Vec<PostgresServiceStatus>,
    pub local_services: Vec<LocalServiceStatus>,
    pub tips: Vec<crate::tips::ToolTip>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub name: String,
    pub path: String,
    pub exists: bool,
    pub pins: BTreeMap<ToolId, ResolvedSource>,
    pub resolved: BTreeMap<ToolId, ActiveToolStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UninstallPlan {
    pub tool: ToolId,
    pub version: String,
    pub source: crate::discovery::InstallSource,
    pub action_description: String,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReport {
    pub platform: String,
    pub home_dir: String,
    pub shims_dir: String,
    pub shims_on_path: bool,
    pub shell_rc_configured: bool,
    pub configured_shell_files: Vec<String>,
    pub cli_installed: bool,
    pub cli_path: String,
    pub shim_count: usize,
    pub shell_snippets: Vec<ShellSnippet>,
}

pub struct ToolManager {
    paths: AppPaths,
    platform: Platform,
    client: Client,
}

impl ToolManager {
    pub fn new() -> Result<Self> {
        let paths = AppPaths::detect()?;
        Self::with_paths(paths)
    }

    pub fn with_paths(paths: AppPaths) -> Result<Self> {
        paths.ensure_layout()?;
        let platform = Platform::current()?;
        let client = build_http_client()?;
        Ok(Self {
            paths,
            platform,
            client,
        })
    }

    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }

    pub fn platform(&self) -> Platform {
        self.platform
    }

    pub fn load_config(&self) -> Result<GlobalConfig> {
        GlobalConfig::load(&self.paths)
    }

    pub fn keep_in_tray(&self) -> Result<bool> {
        Ok(self.load_config()?.keep_in_tray)
    }

    pub fn set_keep_in_tray(&self, enabled: bool) -> Result<bool> {
        let mut cfg = self.load_config()?;
        cfg.keep_in_tray = enabled;
        cfg.save(&self.paths)?;
        Ok(cfg.keep_in_tray)
    }

    pub fn list_installed(&self, tool: ToolId) -> Result<Vec<InstalledVersion>> {
        let config = self.load_config()?;
        let (items, _, _) = self.list_installed_with_active(&config, tool);
        Ok(items)
    }

    fn list_installed_with_active(
        &self,
        config: &GlobalConfig,
        tool: ToolId,
    ) -> (Vec<InstalledVersion>, Option<String>, Option<String>) {
        let default_ver = config.default_version(tool).map(String::from);
        let discovered = crate::discovery::discover_all_installed(&self.paths, tool);

        // Effective active version: ManageApps global default first, else detected live system active
        let (active_version, active_source) = if let Some(ref gv) = default_ver {
            let exists = discovered.iter().any(|d| d.version == *gv);
            if exists {
                (Some(gv.clone()), Some("ManageApps".to_string()))
            } else {
                (None, None)
            }
        } else if let Some(sys) =
            crate::discovery::detect_system_active(&self.paths, tool, &discovered)
        {
            (Some(sys.version), Some(sys.source.label().to_string()))
        } else {
            (None, None)
        };

        let items = discovered
            .into_iter()
            .map(|d| {
                let size_bytes = if d.source.is_managed() {
                    dir_size_bytes(&d.root_path)
                } else {
                    0
                };
                let is_global_default = default_ver.as_deref() == Some(d.version.as_str());
                let is_active = active_version.as_deref() == Some(d.version.as_str());
                InstalledVersion {
                    tool: d.tool,
                    is_global_default,
                    is_active,
                    path: d.root_path.to_string_lossy().to_string(),
                    bin_dir: d.bin_dir.to_string_lossy().to_string(),
                    source: d.source,
                    formula: d.formula,
                    version: d.version,
                    size_bytes,
                }
            })
            .collect();

        (items, active_version, active_source)
    }

    pub fn overview(&self) -> Result<Vec<ToolOverview>> {
        let config = self.load_config()?;
        let mut out = Vec::new();
        for &tool in ToolId::all() {
            let (installed, active_version, active_source) =
                self.list_installed_with_active(&config, tool);
            let global_default = config.default_version(tool).map(String::from);
            let postgres_services = if tool == ToolId::Postgres {
                installed
                    .iter()
                    .filter_map(|v| postgres::status(&self.paths, &config, &v.version).ok())
                    .collect()
            } else {
                Vec::new()
            };
            let local_services = if matches!(tool, ToolId::Caddy | ToolId::Mailpit | ToolId::Nginx)
            {
                installed
                    .iter()
                    .filter_map(|v| services::status(&self.paths, &config, tool, &v.version).ok())
                    .collect()
            } else {
                Vec::new()
            };
            let service_port = if tool == ToolId::Postgres {
                postgres_services
                    .iter()
                    .find(|s| s.running)
                    .or_else(|| {
                        active_version
                            .as_deref()
                            .and_then(|av| postgres_services.iter().find(|s| s.version == av))
                    })
                    .or_else(|| postgres_services.first())
                    .map(|s| s.port)
            } else if !local_services.is_empty() {
                local_services
                    .iter()
                    .find(|s| s.running)
                    .or_else(|| local_services.first())
                    .map(|s| s.port)
            } else {
                None
            };
            let tips = crate::tips::tips_for_tool(tool, active_version.as_deref(), service_port);
            out.push(ToolOverview {
                metadata: tool.metadata(),
                installed,
                global_default,
                active_version,
                active_source,
                postgres_services,
                local_services,
                tips,
            });
        }
        Ok(out)
    }

    pub fn tips(&self, tool: ToolId) -> Result<Vec<crate::tips::ToolTip>> {
        let config = self.load_config()?;
        let (_, active_version, _) = self.list_installed_with_active(&config, tool);
        let service_port = match tool {
            ToolId::Postgres => active_version
                .as_deref()
                .map(|v| postgres::get_version_config(&config, v).port),
            ToolId::Caddy | ToolId::Mailpit | ToolId::Nginx => active_version
                .as_deref()
                .map(|v| services::get_service_config(&config, tool, v).port),
            _ => None,
        };
        Ok(crate::tips::tips_for_tool(
            tool,
            active_version.as_deref(),
            service_port,
        ))
    }

    pub async fn list_remote(
        &self,
        tool: ToolId,
        force_refresh: bool,
    ) -> Result<Vec<RemoteVersion>> {
        let cache_file = self.paths.remote_cache_file(tool);
        if !force_refresh
            && cache_file.is_file()
            && let Ok(raw) = fs::read_to_string(&cache_file)
            && let Ok(cached) = serde_json::from_str::<RemoteCacheEntry>(&raw)
            && cached.platform == self.platform
            && Utc::now() - cached.fetched_at < Duration::minutes(REMOTE_CACHE_TTL_MINUTES)
        {
            return Ok(cached.versions);
        }

        let provider = provider_for(tool);
        let versions = provider
            .fetch_remote_versions(&self.client, self.platform)
            .await?;

        let entry = RemoteCacheEntry {
            fetched_at: Utc::now(),
            platform: self.platform,
            versions: versions.clone(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&entry) {
            let _ = fs::write(&cache_file, json);
        }

        Ok(versions)
    }

    pub async fn install<F>(
        &self,
        tool: ToolId,
        version_query: &str,
        mut on_progress: F,
    ) -> Result<InstalledVersion>
    where
        F: FnMut(InstallProgress),
    {
        self.paths.ensure_layout()?;
        let remote_versions = self.list_remote(tool, false).await?;
        let candidates: Vec<String> = remote_versions.iter().map(|v| v.version.clone()).collect();
        let matched = version::resolve_best(&candidates, version_query).ok_or_else(|| {
            Error::VersionNotFound {
                tool: tool.to_string(),
                version: version_query.to_string(),
            }
        })?;
        let remote = remote_versions
            .iter()
            .find(|v| v.version == matched)
            .expect("resolved version must exist")
            .clone();

        let dest_dir = self.paths.version_dir(tool, &remote.version);
        if dest_dir.is_dir() {
            on_progress(InstallProgress {
                tool,
                version: remote.version.clone(),
                stage: "already_installed".into(),
                downloaded: 0,
                total: None,
                percent: Some(100.0),
            });
            return self.installed_record(tool, &remote.version);
        }

        let stamp = Utc::now().timestamp_millis();
        let download_path = self
            .paths
            .tmp_dir()
            .join(format!("{}-{}-{}-{}", tool.as_str(), remote.version, stamp, remote.filename));
        let staging_dir = self
            .paths
            .tmp_dir()
            .join(format!("stage-{}-{}-{}", tool.as_str(), remote.version, stamp));

        let ver_clone = remote.version.clone();
        let dl_result = download_file(&self.client, &remote.download_url, &download_path, |p: DownloadProgress| {
            let percent = p
                .total
                .filter(|&t| t > 0)
                .map(|t| (p.downloaded as f64 / t as f64) * 100.0);
            on_progress(InstallProgress {
                tool,
                version: ver_clone.clone(),
                stage: p.stage,
                downloaded: p.downloaded,
                total: p.total,
                percent,
            });
        })
        .await;

        if let Err(err) = dl_result {
            let _ = fs::remove_file(&download_path);
            return Err(err);
        }

        on_progress(InstallProgress {
            tool,
            version: remote.version.clone(),
            stage: "extracting".into(),
            downloaded: 0,
            total: None,
            percent: None,
        });

        let provider = provider_for(tool);
        let kind = provider.archive_kind(&remote);

        let extract_result = unpack_to_staging(&download_path, &staging_dir, kind)
            .and_then(|_| provider.post_install(&staging_dir))
            .and_then(|_| commit_staging(&staging_dir, &dest_dir));

        let _ = fs::remove_file(&download_path);
        if let Err(err) = extract_result {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(err);
        }

        // If this is the first installed version of the tool, auto-select it as global default
        let mut config = self.load_config()?;
        if config.default_version(tool).is_none() {
            config.set_default(tool, remote.version.clone());
            config.save(&self.paths)?;
        }
        shims::rebuild_all_shims(&self.paths, &config)?;

        on_progress(InstallProgress {
            tool,
            version: remote.version.clone(),
            stage: "done".into(),
            downloaded: 0,
            total: None,
            percent: Some(100.0),
        });

        self.installed_record(tool, &remote.version)
    }

    pub fn uninstall_plan(&self, tool: ToolId, version_query: &str) -> Result<UninstallPlan> {
        let found = crate::discovery::find_installed(&self.paths, tool, version_query)
            .ok_or_else(|| Error::VersionNotInstalled {
                tool: tool.to_string(),
                version: version_query.to_string(),
            })?;

        let (action_description, warning) = match found.source {
            crate::discovery::InstallSource::Managed => {
                let warn = if tool == ToolId::Postgres {
                    Some(
                        "The PostgreSQL server will be stopped. Your data directory under ~/.manage-apps/data/postgres is kept unless deleted separately."
                            .to_string(),
                    )
                } else {
                    None
                };
                (
                    format!("Delete ManageApps installation at {}", found.root_path.display()),
                    warn,
                )
            }
            crate::discovery::InstallSource::Homebrew => {
                let formula = found.formula.as_deref().unwrap_or(tool.as_str());
                if is_old_unlinked_homebrew_keg(&found.root_path, formula) {
                    (
                        format!(
                            "Remove older unlinked Homebrew keg at {}",
                            found.root_path.display()
                        ),
                        None,
                    )
                } else {
                    (
                        format!("Run `brew uninstall {formula}`"),
                        Some(format!(
                            "Homebrew will uninstall formula '{formula}'. If other Homebrew packages depend on it, Homebrew may refuse unless unlinked."
                        )),
                    )
                }
            }
            crate::discovery::InstallSource::Nvm => (
                format!("Delete NVM Node directory at {}", found.root_path.display()),
                None,
            ),
            crate::discovery::InstallSource::Proto => (
                format!(
                    "Uninstall Proto tool {} {} ({})",
                    tool.as_str(),
                    found.version,
                    found.root_path.display()
                ),
                None,
            ),
            crate::discovery::InstallSource::Corepack => (
                format!(
                    "Remove Corepack cached {} {} at {}",
                    tool.display_name(),
                    found.version,
                    found.root_path.display()
                ),
                None,
            ),
            crate::discovery::InstallSource::PostgresApp => {
                let pg_status = self
                    .load_config()
                    .ok()
                    .and_then(|cfg| postgres::status(&self.paths, &cfg, &found.version).ok());
                let data_dir = pg_status
                    .map(|s| s.data_dir)
                    .unwrap_or_else(|| format!("~/Library/Application Support/Postgres/var-{}", found.version));
                (
                    format!(
                        "Stop PostgreSQL {} and remove cluster data at {}",
                        found.version, data_dir
                    ),
                    Some(
                        "All databases and tables stored in this PostgreSQL cluster data directory will be permanently deleted. Postgres.app itself remains installed."
                            .to_string(),
                    ),
                )
            }
            crate::discovery::InstallSource::System => (
                format!("Delete executable file at {}", found.root_path.display()),
                Some(
                    "Removes this standalone binary from your system. Ensure it is not needed by other system scripts."
                        .to_string(),
                ),
            ),
        };

        Ok(UninstallPlan {
            tool,
            version: found.version,
            source: found.source,
            action_description,
            warning,
        })
    }

    pub fn uninstall(&self, tool: ToolId, version_query: &str) -> Result<String> {
        let found = crate::discovery::find_installed(&self.paths, tool, version_query)
            .ok_or_else(|| Error::VersionNotInstalled {
                tool: tool.to_string(),
                version: version_query.to_string(),
            })?;

        let resolved = found.version.clone();
        let mut config = self.load_config()?;

        // Stop local service gracefully if running before removing binaries/data
        if tool == ToolId::Postgres {
            let _ = postgres::stop_cluster(&self.paths, &config, &resolved);
        } else if matches!(tool, ToolId::Caddy | ToolId::Mailpit | ToolId::Nginx) {
            let _ = services::stop(&self.paths, &config, tool, &resolved);
        }

        match found.source {
            crate::discovery::InstallSource::Managed => {
                let dir = self.paths.version_dir(tool, &resolved);
                if dir.exists() {
                    fs::remove_dir_all(&dir)?;
                }
            }
            crate::discovery::InstallSource::Homebrew => {
                let formula = found.formula.as_deref().unwrap_or(tool.as_str());
                if is_old_unlinked_homebrew_keg(&found.root_path, formula) {
                    fs::remove_dir_all(&found.root_path)?;
                } else {
                    let brew = find_brew_binary().ok_or_else(|| {
                        Error::Other(
                            "Homebrew (`brew`) executable not found in /opt/homebrew/bin, /usr/local/bin, or PATH"
                                .to_string(),
                        )
                    })?;
                    let output = std::process::Command::new(&brew)
                        .args(["uninstall", formula])
                        .output()?;
                    if !output.status.success() {
                        let stderr = String::from_utf8_lossy(&output.stderr);
                        let stdout = String::from_utf8_lossy(&output.stdout);
                        return Err(Error::CommandFailed {
                            cmd: format!("brew uninstall {formula}"),
                            message: format!("{stderr}\n{stdout}").trim().to_string(),
                        });
                    }
                }
            }
            crate::discovery::InstallSource::Nvm => {
                // Safety check: ensure path is under NVM's versions/node directory
                let path_str = found.root_path.to_string_lossy();
                if !path_str.contains("versions/node") {
                    return Err(Error::Other(format!(
                        "refusing to delete unexpected NVM path: {path_str}"
                    )));
                }
                if found.root_path.exists() {
                    fs::remove_dir_all(&found.root_path)?;
                }
            }
            crate::discovery::InstallSource::Proto => {
                if let Some(proto_bin) = find_proto_binary() {
                    let output = std::process::Command::new(&proto_bin)
                        .args(["uninstall", tool.as_str(), &resolved, "--yes"])
                        .output()?;
                    if !output.status.success() && found.root_path.exists() {
                        // Fallback to removing the tool version directory directly
                        fs::remove_dir_all(&found.root_path)?;
                    }
                } else if found.root_path.exists() {
                    fs::remove_dir_all(&found.root_path)?;
                }
            }
            crate::discovery::InstallSource::Corepack => {
                let path_str = found.root_path.to_string_lossy();
                if !path_str.contains("corepack") {
                    return Err(Error::Other(format!(
                        "refusing to delete unexpected Corepack path: {path_str}"
                    )));
                }
                if found.root_path.exists() {
                    fs::remove_dir_all(&found.root_path)?;
                }
                // Clear `lastKnownGood.json` entry if it pointed to the removed version
                if let Some(corepack_root) = found
                    .root_path
                    .parent()
                    .and_then(|p| p.parent())
                    .and_then(|p| p.parent())
                {
                    clear_corepack_lkg_if_matches(corepack_root, tool.as_str(), &resolved);
                }
            }
            crate::discovery::InstallSource::PostgresApp => {
                // Remove Postgres.app cluster data dir (`var-<ver>`) and ManageApps data dir if present
                if let Some(home) = dirs::home_dir() {
                    let var_dir = home
                        .join("Library/Application Support/Postgres")
                        .join(format!("var-{resolved}"));
                    if var_dir.exists() {
                        fs::remove_dir_all(&var_dir)?;
                    }
                }
                let managed_data = self.paths.postgres_data_dir(&resolved);
                if managed_data.exists() {
                    fs::remove_dir_all(&managed_data)?;
                }
                config.postgres.remove(&resolved);
                config.save(&self.paths)?;
            }
            crate::discovery::InstallSource::System => {
                if found.root_path.is_file() || found.root_path.is_symlink() {
                    fs::remove_file(&found.root_path).map_err(|source| Error::IoPath {
                        path: found.root_path.clone(),
                        source,
                    })?;
                } else {
                    return Err(Error::Other(format!(
                        "cannot uninstall non-file system path: {}",
                        found.root_path.display()
                    )));
                }
            }
        }

        // Clean up service config entry if present
        let svc_key = format!("{}:{resolved}", tool.as_str());
        let mut config_dirty = config.services.remove(&svc_key).is_some();

        // If this was the global default, switch to next highest installed version or clear
        if config.default_version(tool) == Some(resolved.as_str()) {
            let remaining = self.list_installed(tool)?;
            if let Some(next) = remaining.first() {
                config.set_default(tool, next.version.clone());
            } else {
                config.clear_default(tool);
            }
            config_dirty = true;
        }
        if config_dirty {
            config.save(&self.paths)?;
        }

        shims::rebuild_all_shims(&self.paths, &config)?;
        Ok(resolved)
    }

    pub fn set_global(&self, tool: ToolId, version_query: &str) -> Result<String> {
        let resolved = self.resolve_installed_version(tool, version_query)?;
        let mut config = self.load_config()?;
        config.set_default(tool, resolved.clone());
        config.save(&self.paths)?;
        shims::rebuild_all_shims(&self.paths, &config)?;
        Ok(resolved)
    }

    pub fn set_local(&self, dir: &Path, tool: ToolId, version_query: &str) -> Result<(String, PathBuf)> {
        let resolved = self.resolve_installed_version(tool, version_query)?;
        let mut project_cfg = ProjectConfig::load_from_dir(dir)?.unwrap_or_default();
        project_cfg.tools.insert(tool, resolved.clone());
        let written = project_cfg.save_to_dir(dir)?;

        let mut global = self.load_config()?;
        global.register_project(dir);
        global.save(&self.paths)?;

        Ok((resolved, written))
    }

    pub fn unset_local(&self, dir: &Path, tool: ToolId) -> Result<()> {
        if let Some(mut project_cfg) = ProjectConfig::load_from_dir(dir)? {
            project_cfg.tools.remove(&tool);
            project_cfg.save_to_dir(dir)?;
        }
        Ok(())
    }

    pub fn resolve_active(&self, tool: ToolId, cwd: &Path) -> Result<ActiveToolStatus> {
        let config = self.load_config()?;

        let (requested, source, source_path) =
            if let Some(proj) = resolve_project_version(cwd, tool) {
                (Some(proj.version), proj.source, proj.path)
            } else if let Some(global) = config.default_version(tool) {
                (
                    Some(global.to_string()),
                    "global".to_string(),
                    Some(self.paths.config_file().to_string_lossy().to_string()),
                )
            } else {
                let discovered = crate::discovery::discover_all_installed(&self.paths, tool);
                if let Some(sys) =
                    crate::discovery::detect_system_active(&self.paths, tool, &discovered)
                {
                    (
                        Some(sys.version),
                        format!("system: {}", sys.source.label()),
                        Some(sys.bin_dir.to_string_lossy().to_string()),
                    )
                } else {
                    (None, "none".to_string(), None)
                }
            };

        let found = requested
            .as_deref()
            .and_then(|q| crate::discovery::find_installed(&self.paths, tool, q));

        let binary_path = found.as_ref().and_then(|d| {
            let primary = tool.primary_binaries()[0];
            let p = d.bin_dir.join(primary);
            if p.exists() {
                return Some(p.to_string_lossy().to_string());
            }
            if tool == ToolId::Pnpm {
                for script in ["pnpm.mjs", "pnpm.cjs"] {
                    let s = d.bin_dir.join(script);
                    if s.is_file() {
                        return Some(s.to_string_lossy().to_string());
                    }
                }
            }
            if tool == ToolId::Yarn {
                let s = d.bin_dir.join("yarn.js");
                if s.is_file() {
                    return Some(s.to_string_lossy().to_string());
                }
            }
            None
        });

        Ok(ActiveToolStatus {
            tool,
            is_installed: found.is_some(),
            active_version: found.map(|d| d.version),
            requested_version: requested,
            source,
            source_path,
            binary_path,
        })
    }

    pub fn resolve_binary_for_shim(&self, bin_name: &str, cwd: &Path) -> Result<(PathBuf, PathBuf)> {
        shims::resolve_binary_fast(&self.paths, bin_name, cwd)
    }

    pub fn list_projects(&self) -> Result<Vec<ProjectSummary>> {
        let config = self.load_config()?;
        let mut list = Vec::new();
        for entry in &config.projects {
            list.push(self.inspect_project(entry)?);
        }
        Ok(list)
    }

    pub fn add_project(&self, dir: &Path) -> Result<ProjectSummary> {
        if !dir.is_dir() {
            return Err(Error::Other(format!(
                "directory does not exist: {}",
                dir.display()
            )));
        }
        let mut config = self.load_config()?;
        config.register_project(dir);
        config.save(&self.paths)?;

        let canonical = dir
            .canonicalize()
            .unwrap_or_else(|_| dir.to_path_buf())
            .to_string_lossy()
            .to_string();
        let entry = config
            .projects
            .iter()
            .find(|p| p.path == canonical)
            .cloned()
            .unwrap_or(ProjectEntry {
                name: dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Project")
                    .to_string(),
                path: canonical,
            });
        self.inspect_project(&entry)
    }

    pub fn remove_project(&self, path: &str) -> Result<()> {
        let mut config = self.load_config()?;
        config.remove_project(path);
        config.save(&self.paths)
    }

    pub fn save_project_tools(
        &self,
        dir: &Path,
        tools: BTreeMap<ToolId, String>,
    ) -> Result<ProjectSummary> {
        let cleaned: BTreeMap<ToolId, String> = tools
            .into_iter()
            .filter(|(_, v)| !v.trim().is_empty())
            .map(|(k, v)| (k, version::normalize(&v)))
            .collect();
        let cfg = ProjectConfig { tools: cleaned };
        cfg.save_to_dir(dir)?;
        self.add_project(dir)
    }

    fn inspect_project(&self, entry: &ProjectEntry) -> Result<ProjectSummary> {
        let dir = Path::new(&entry.path);
        let exists = dir.is_dir();
        let pins = if exists {
            inspect_directory_pins(dir)
        } else {
            BTreeMap::new()
        };
        let mut resolved = BTreeMap::new();
        if exists {
            for &tool in ToolId::all() {
                if let Ok(st) = self.resolve_active(tool, dir) {
                    resolved.insert(tool, st);
                }
            }
        }
        Ok(ProjectSummary {
            name: entry.name.clone(),
            path: entry.path.clone(),
            exists,
            pins,
            resolved,
        })
    }

    pub fn rebuild_shims(&self) -> Result<Vec<String>> {
        let config = self.load_config()?;
        shims::rebuild_all_shims(&self.paths, &config)
    }

    pub fn doctor(&self) -> Result<DoctorReport> {
        let shims_dir = self.paths.shims_dir();
        let shim_count = fs::read_dir(&shims_dir)
            .map(|rd| rd.flatten().count())
            .unwrap_or(0);
        let cli_path = self.paths.cli_binary();
        let configured_shell_files = shims::detect_configured_shell_files(&self.paths);
        let shell_rc_configured = !configured_shell_files.is_empty();

        Ok(DoctorReport {
            platform: self.platform.to_string(),
            home_dir: self.paths.root().to_string_lossy().to_string(),
            shims_dir: shims_dir.to_string_lossy().to_string(),
            shims_on_path: shims::is_shims_on_path(&self.paths),
            shell_rc_configured,
            configured_shell_files,
            cli_installed: cli_path.is_file(),
            cli_path: cli_path.to_string_lossy().to_string(),
            shim_count,
            shell_snippets: shims::shell_init_snippets(&self.paths),
        })
    }

    // --- PostgreSQL cluster helpers ---

    pub fn postgres_status(&self, version: &str) -> Result<PostgresServiceStatus> {
        let resolved = self.resolve_installed_version(ToolId::Postgres, version)?;
        let config = self.load_config()?;
        postgres::status(&self.paths, &config, &resolved)
    }

    pub fn postgres_init(&self, version: &str, port: Option<u16>) -> Result<PostgresServiceStatus> {
        let resolved = self.resolve_installed_version(ToolId::Postgres, version)?;
        let mut config = self.load_config()?;
        postgres::init_cluster(&self.paths, &mut config, &resolved, port)
    }

    pub fn postgres_start(&self, version: &str) -> Result<PostgresServiceStatus> {
        let resolved = self.resolve_installed_version(ToolId::Postgres, version)?;
        let mut config = self.load_config()?;
        postgres::start_cluster(&self.paths, &mut config, &resolved)
    }

    pub fn postgres_stop(&self, version: &str) -> Result<PostgresServiceStatus> {
        let resolved = self.resolve_installed_version(ToolId::Postgres, version)?;
        let config = self.load_config()?;
        postgres::stop_cluster(&self.paths, &config, &resolved)
    }

    pub fn postgres_set_port(&self, version: &str, port: u16) -> Result<PostgresServiceStatus> {
        let resolved = self.resolve_installed_version(ToolId::Postgres, version)?;
        let mut config = self.load_config()?;
        postgres::set_port(&self.paths, &mut config, &resolved, port)?;
        postgres::status(&self.paths, &config, &resolved)
    }

    pub fn postgres_logs(&self, version: &str, lines: usize) -> Result<String> {
        let resolved = self.resolve_installed_version(ToolId::Postgres, version)?;
        postgres::read_logs(&self.paths, &resolved, lines)
    }

    // --- Generic local service helpers (Caddy, Mailpit, Nginx) ---

    pub fn service_status(&self, tool: ToolId, version: &str) -> Result<LocalServiceStatus> {
        let resolved = self.resolve_installed_version(tool, version)?;
        let config = self.load_config()?;
        services::status(&self.paths, &config, tool, &resolved)
    }

    pub fn service_start(&self, tool: ToolId, version: &str) -> Result<LocalServiceStatus> {
        let resolved = self.resolve_installed_version(tool, version)?;
        let config = self.load_config()?;
        services::start(&self.paths, &config, tool, &resolved)
    }

    pub fn service_stop(&self, tool: ToolId, version: &str) -> Result<LocalServiceStatus> {
        let resolved = self.resolve_installed_version(tool, version)?;
        let config = self.load_config()?;
        services::stop(&self.paths, &config, tool, &resolved)
    }

    pub fn service_set_ports(
        &self,
        tool: ToolId,
        version: &str,
        port: u16,
        secondary_port: Option<u16>,
    ) -> Result<LocalServiceStatus> {
        let resolved = self.resolve_installed_version(tool, version)?;
        let mut config = self.load_config()?;
        services::set_service_ports(&self.paths, &mut config, tool, &resolved, port, secondary_port)?;
        services::status(&self.paths, &config, tool, &resolved)
    }

    pub fn service_logs(&self, tool: ToolId, version: &str, lines: usize) -> Result<String> {
        let resolved = self.resolve_installed_version(tool, version)?;
        services::read_logs(&self.paths, tool, &resolved, lines)
    }

    // --- Port & Process Monitor ---

    pub fn list_listening_ports(&self) -> Result<Vec<ListeningPort>> {
        ports::list_listening_ports()
    }

    pub fn kill_port_process(&self, pid: u32, force: bool) -> Result<()> {
        ports::kill_process(pid, force)
    }

    // --- Setup Export / Import ---

    pub fn export_setup_json(&self) -> Result<String> {
        let config = self.load_config()?;
        let snapshot = SetupSnapshot {
            schema_version: 1,
            exported_at: Utc::now().to_rfc3339(),
            defaults: config.defaults,
            postgres: config.postgres,
            services: config.services,
            projects: config.projects,
            keep_in_tray: config.keep_in_tray,
        };
        Ok(serde_json::to_string_pretty(&snapshot)?)
    }

    pub fn import_setup_json(&self, json: &str) -> Result<SetupSnapshot> {
        let snapshot: SetupSnapshot = serde_json::from_str(json)?;
        let mut config = self.load_config()?;
        for (tool, ver) in &snapshot.defaults {
            config.defaults.insert(*tool, ver.clone());
        }
        for (ver, pg_cfg) in &snapshot.postgres {
            config.postgres.insert(ver.clone(), pg_cfg.clone());
        }
        for (key, svc_cfg) in &snapshot.services {
            config.services.insert(key.clone(), svc_cfg.clone());
        }
        for proj in &snapshot.projects {
            if !config.projects.iter().any(|p| p.path == proj.path) {
                config.projects.push(proj.clone());
            }
        }
        config.keep_in_tray = snapshot.keep_in_tray;
        config.save(&self.paths)?;
        shims::rebuild_all_shims(&self.paths, &config)?;
        Ok(snapshot)
    }

    fn resolve_installed_version(&self, tool: ToolId, query: &str) -> Result<String> {
        let installed: Vec<String> = self
            .list_installed(tool)?
            .into_iter()
            .map(|v| v.version)
            .collect();
        version::resolve_best(&installed, query)
            .map(String::from)
            .ok_or_else(|| Error::VersionNotInstalled {
                tool: tool.to_string(),
                version: query.to_string(),
            })
    }

    fn installed_record(&self, tool: ToolId, ver: &str) -> Result<InstalledVersion> {
        let config = self.load_config()?;
        let path = self.paths.version_dir(tool, ver);
        let bin_dir = self.paths.version_bin_dir(tool, ver);
        let is_global_default = config.default_version(tool) == Some(ver);
        Ok(InstalledVersion {
            tool,
            version: ver.to_string(),
            is_global_default,
            is_active: is_global_default,
            size_bytes: dir_size_bytes(&path),
            path: path.to_string_lossy().to_string(),
            bin_dir: bin_dir.to_string_lossy().to_string(),
            source: crate::discovery::InstallSource::Managed,
            formula: None,
        })
    }
}

fn find_brew_binary() -> Option<PathBuf> {
    for candidate in ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let p = dir.join("brew");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn find_proto_binary() -> Option<PathBuf> {
    if let Some(home) = dirs::home_dir() {
        let p = home.join(".proto/bin/proto");
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Returns true when a Homebrew formula folder has multiple installed version kegs
/// AND `keg_path` is NOT the currently linked `opt/<formula>` keg (so removing just
/// that single old keg safely cleans it up without uninstalling the newer version).
fn is_old_unlinked_homebrew_keg(keg_path: &Path, formula: &str) -> bool {
    let Some(formula_dir) = keg_path.parent() else {
        return false;
    };
    let sibling_count = fs::read_dir(formula_dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    e.path().is_dir()
                        && !e.file_name().to_string_lossy().starts_with('.')
                })
                .count()
        })
        .unwrap_or(0);
    if sibling_count <= 1 {
        return false;
    }

    let Some(cellar_dir) = formula_dir.parent() else {
        return false;
    };
    let Some(prefix_dir) = cellar_dir.parent() else {
        return false;
    };
    let opt_link = prefix_dir.join("opt").join(formula);
    match (fs::canonicalize(&opt_link), fs::canonicalize(keg_path)) {
        (Ok(linked), Ok(target)) => linked != target,
        _ => false,
    }
}

fn clear_corepack_lkg_if_matches(corepack_root: &Path, key: &str, removed_ver: &str) {
    let lkg = corepack_root.join("lastKnownGood.json");
    let Ok(raw) = fs::read_to_string(&lkg) else {
        return;
    };
    let Ok(mut json) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    if let Some(obj) = json.as_object_mut()
        && obj
            .get(key)
            .and_then(|v| v.as_str())
            .is_some_and(|v| version::normalize(v) == removed_ver)
    {
        obj.remove(key);
        if let Ok(updated) = serde_json::to_string_pretty(&json) {
            let _ = fs::write(&lkg, updated);
        }
    }
}

fn dir_size_bytes(path: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                total += meta.len();
            } else if meta.is_dir() && !meta.file_type().is_symlink() {
                total += dir_size_bytes(&p);
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_managed_uninstall_and_corepack_lkg_cleanup() {
        let root = tempdir().unwrap();
        let paths = AppPaths::from_root(root.path());
        let mgr = ToolManager::with_paths(paths.clone()).unwrap();

        // Simulate two managed PHP installs
        for ver in ["8.3.10", "8.4.12"] {
            let bin = paths.version_bin_dir(ToolId::Php, ver);
            fs::create_dir_all(&bin).unwrap();
            fs::write(bin.join("php"), "#!/bin/sh\n").unwrap();
        }
        mgr.set_global(ToolId::Php, "8.4.12").unwrap();

        let plan = mgr.uninstall_plan(ToolId::Php, "8.4.12").unwrap();
        assert_eq!(plan.version, "8.4.12");
        assert!(plan.action_description.contains("8.4.12"));

        let removed = mgr.uninstall(ToolId::Php, "8.4.12").unwrap();
        assert_eq!(removed, "8.4.12");
        assert!(!paths.version_dir(ToolId::Php, "8.4.12").exists());
        // Global default falls back cleanly to remaining 8.3.10
        assert_eq!(
            mgr.load_config().unwrap().default_version(ToolId::Php),
            Some("8.3.10")
        );

        // Verify Corepack lastKnownGood cleanup helper
        let cp = tempdir().unwrap();
        fs::write(
            cp.path().join("lastKnownGood.json"),
            r#"{"pnpm": "12.18.0", "yarn": "4.15.0"}"#,
        )
        .unwrap();
        clear_corepack_lkg_if_matches(cp.path(), "pnpm", "12.18.0");
        let after: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(cp.path().join("lastKnownGood.json")).unwrap(),
        )
        .unwrap();
        assert!(after.get("pnpm").is_none());
        assert_eq!(after.get("yarn").and_then(|v| v.as_str()), Some("4.15.0"));
    }
}
