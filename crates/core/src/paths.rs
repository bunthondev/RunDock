use crate::error::{Error, Result};
use crate::providers::ToolId;
use std::fs;
use std::path::{Path, PathBuf};

/// Manages the self-contained directory layout under `~/.manage-apps`
/// (overridable via `MANAGE_APPS_HOME`).
#[derive(Debug, Clone)]
pub struct AppPaths {
    root: PathBuf,
    scan_external: bool,
}

impl AppPaths {
    pub fn detect() -> Result<Self> {
        let scan_external = std::env::var("MANAGE_APPS_NO_EXTERNAL").is_err();
        if let Ok(custom) = std::env::var("MANAGE_APPS_HOME") {
            let trimmed = custom.trim();
            if !trimmed.is_empty() {
                return Ok(Self {
                    root: PathBuf::from(trimmed),
                    scan_external,
                });
            }
        }
        let home = dirs::home_dir()
            .ok_or_else(|| Error::Other("could not determine home directory".into()))?;
        Ok(Self {
            root: home.join(".manage-apps"),
            scan_external,
        })
    }

    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            scan_external: false,
        }
    }

    pub fn with_external_scan(mut self, enabled: bool) -> Self {
        self.scan_external = enabled;
        self
    }

    pub fn scan_external(&self) -> bool {
        self.scan_external
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config_file(&self) -> PathBuf {
        self.root.join("config.toml")
    }

    pub fn bin_dir(&self) -> PathBuf {
        self.root.join("bin")
    }

    pub fn cli_binary(&self) -> PathBuf {
        self.bin_dir().join("manage-apps")
    }

    pub fn shims_dir(&self) -> PathBuf {
        self.root.join("shims")
    }

    pub fn active_dir(&self) -> PathBuf {
        self.root.join("active")
    }

    pub fn active_tool_link(&self, tool: ToolId) -> PathBuf {
        self.active_dir().join(tool.as_str())
    }

    pub fn versions_dir(&self) -> PathBuf {
        self.root.join("versions")
    }

    pub fn tool_versions_dir(&self, tool: ToolId) -> PathBuf {
        self.versions_dir().join(tool.as_str())
    }

    pub fn version_dir(&self, tool: ToolId, version: &str) -> PathBuf {
        self.tool_versions_dir(tool).join(version)
    }

    pub fn version_bin_dir(&self, tool: ToolId, version: &str) -> PathBuf {
        self.version_dir(tool, version).join("bin")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }

    pub fn remote_cache_file(&self, tool: ToolId) -> PathBuf {
        self.cache_dir().join(format!("{}-remote.json", tool.as_str()))
    }

    pub fn tmp_dir(&self) -> PathBuf {
        self.root.join("tmp")
    }

    pub fn data_dir(&self) -> PathBuf {
        self.root.join("data")
    }

    pub fn postgres_data_dir(&self, version: &str) -> PathBuf {
        self.data_dir().join("postgres").join(version)
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    pub fn postgres_log_file(&self, version: &str) -> PathBuf {
        self.logs_dir().join(format!("postgres-{version}.log"))
    }

    pub fn ensure_layout(&self) -> Result<()> {
        for dir in [
            self.root.clone(),
            self.bin_dir(),
            self.shims_dir(),
            self.active_dir(),
            self.versions_dir(),
            self.cache_dir(),
            self.tmp_dir(),
            self.data_dir(),
            self.logs_dir(),
        ] {
            fs::create_dir_all(&dir).map_err(|source| Error::IoPath { path: dir, source })?;
        }
        Ok(())
    }
}
