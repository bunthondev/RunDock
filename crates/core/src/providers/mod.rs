pub mod node;
pub mod php;
pub mod pnpm;
pub mod postgres;
pub mod python;

use crate::error::{Error, Result};
use crate::platform::Platform;
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolId {
    Node,
    Pnpm,
    Python,
    Php,
    Postgres,
}

impl ToolId {
    pub fn all() -> &'static [ToolId] {
        &[
            ToolId::Node,
            ToolId::Pnpm,
            ToolId::Python,
            ToolId::Php,
            ToolId::Postgres,
        ]
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ToolId::Node => "node",
            ToolId::Pnpm => "pnpm",
            ToolId::Python => "python",
            ToolId::Php => "php",
            ToolId::Postgres => "postgres",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            ToolId::Node => "Node.js",
            ToolId::Pnpm => "pnpm",
            ToolId::Python => "Python",
            ToolId::Php => "PHP",
            ToolId::Postgres => "PostgreSQL",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ToolId::Node => "JavaScript runtime with npm, npx, and corepack",
            ToolId::Pnpm => "Fast, disk-space efficient Node.js package manager",
            ToolId::Python => "Standalone relocatable CPython builds (python-build-standalone)",
            ToolId::Php => "Self-contained static PHP CLI binaries with common extensions",
            ToolId::Postgres => "Standalone PostgreSQL binaries with multi-version cluster control",
        }
    }

    pub fn category(self) -> &'static str {
        match self {
            ToolId::Postgres => "database",
            ToolId::Pnpm => "package-manager",
            _ => "runtime",
        }
    }

    pub fn primary_binaries(self) -> &'static [&'static str] {
        match self {
            ToolId::Node => &["node", "npm", "npx", "corepack"],
            ToolId::Pnpm => &["pnpm"],
            ToolId::Python => &["python", "python3", "pip", "pip3"],
            ToolId::Php => &["php"],
            ToolId::Postgres => &[
                "postgres",
                "psql",
                "pg_ctl",
                "initdb",
                "pg_dump",
                "pg_restore",
                "createdb",
                "dropdb",
            ],
        }
    }

    pub fn version_files(self) -> &'static [&'static str] {
        match self {
            ToolId::Node => &[".manage-apps.toml", ".tool-versions", ".node-version", ".nvmrc"],
            ToolId::Pnpm => &[".manage-apps.toml", ".tool-versions", "package.json"],
            ToolId::Python => &[".manage-apps.toml", ".tool-versions", ".python-version"],
            ToolId::Php => &[".manage-apps.toml", ".tool-versions", ".php-version"],
            ToolId::Postgres => &[".manage-apps.toml", ".tool-versions"],
        }
    }

    pub fn metadata(self) -> ToolMetadata {
        ToolMetadata {
            id: self,
            name: self.display_name().to_string(),
            description: self.description().to_string(),
            category: self.category().to_string(),
            binaries: self
                .primary_binaries()
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            version_files: self
                .version_files()
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            is_service: self == ToolId::Postgres,
        }
    }
}

impl fmt::Display for ToolId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ToolId {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "node" | "nodejs" => Ok(ToolId::Node),
            "pnpm" => Ok(ToolId::Pnpm),
            "python" | "python3" | "py" => Ok(ToolId::Python),
            "php" => Ok(ToolId::Php),
            "postgres" | "postgresql" | "pg" => Ok(ToolId::Postgres),
            other => Err(Error::UnknownTool(other.to_string())),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolMetadata {
    pub id: ToolId,
    pub name: String,
    pub description: String,
    pub category: String,
    pub binaries: Vec<String>,
    pub version_files: Vec<String>,
    pub is_service: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveKind {
    TarGz,
    SingleBinaryInTarGz { binary_name: &'static str },
    RawBinary { binary_name: &'static str },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteVersion {
    pub version: String,
    pub download_url: String,
    pub filename: String,
    pub lts: Option<String>,
    pub released_at: Option<String>,
    pub size_bytes: Option<u64>,
    pub prerelease: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledVersion {
    pub tool: ToolId,
    pub version: String,
    pub path: String,
    pub bin_dir: String,
    pub source: crate::discovery::InstallSource,
    pub formula: Option<String>,
    pub is_global_default: bool,
    pub is_active: bool,
    pub size_bytes: u64,
}

#[async_trait]
pub trait ToolProvider: Send + Sync {
    fn id(&self) -> ToolId;

    /// Fetches available downloadable versions for `platform`.
    async fn fetch_remote_versions(
        &self,
        client: &Client,
        platform: Platform,
    ) -> Result<Vec<RemoteVersion>>;

    /// Determines how the downloaded file should be extracted.
    fn archive_kind(&self, remote: &RemoteVersion) -> ArchiveKind;

    /// Optional hook executed right after extraction into `install_dir` (e.g., creating `python` -> `python3` symlink).
    fn post_install(&self, _install_dir: &Path) -> Result<()> {
        Ok(())
    }
}

pub fn provider_for(tool: ToolId) -> Box<dyn ToolProvider> {
    match tool {
        ToolId::Node => Box::new(node::NodeProvider),
        ToolId::Pnpm => Box::new(pnpm::PnpmProvider),
        ToolId::Python => Box::new(python::PythonProvider),
        ToolId::Php => Box::new(php::PhpProvider),
        ToolId::Postgres => Box::new(postgres::PostgresProvider),
    }
}
