pub mod bun;
pub mod caddy;
pub mod composer;
pub mod deno;
pub mod go;
pub mod java;
pub mod mailpit;
pub mod nginx;
pub mod node;
pub mod php;
pub mod pnpm;
pub mod postgres;
pub mod python;
pub mod uv;
pub mod yarn;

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
    // Runtimes
    Node,
    Python,
    Php,
    Go,
    Bun,
    Deno,
    Java,
    // Package Managers
    Pnpm,
    Yarn,
    Composer,
    Uv,
    // Local Services
    Postgres,
    Caddy,
    Mailpit,
    Nginx,
}

impl ToolId {
    pub fn all() -> &'static [ToolId] {
        &[
            ToolId::Node,
            ToolId::Python,
            ToolId::Php,
            ToolId::Go,
            ToolId::Bun,
            ToolId::Deno,
            ToolId::Java,
            ToolId::Pnpm,
            ToolId::Yarn,
            ToolId::Composer,
            ToolId::Uv,
            ToolId::Postgres,
            ToolId::Caddy,
            ToolId::Mailpit,
            ToolId::Nginx,
        ]
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ToolId::Node => "node",
            ToolId::Python => "python",
            ToolId::Php => "php",
            ToolId::Go => "go",
            ToolId::Bun => "bun",
            ToolId::Deno => "deno",
            ToolId::Java => "java",
            ToolId::Pnpm => "pnpm",
            ToolId::Yarn => "yarn",
            ToolId::Composer => "composer",
            ToolId::Uv => "uv",
            ToolId::Postgres => "postgres",
            ToolId::Caddy => "caddy",
            ToolId::Mailpit => "mailpit",
            ToolId::Nginx => "nginx",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            ToolId::Node => "Node.js",
            ToolId::Python => "Python",
            ToolId::Php => "PHP",
            ToolId::Go => "Go",
            ToolId::Bun => "Bun",
            ToolId::Deno => "Deno",
            ToolId::Java => "Java (JDK)",
            ToolId::Pnpm => "pnpm",
            ToolId::Yarn => "Yarn",
            ToolId::Composer => "Composer",
            ToolId::Uv => "uv",
            ToolId::Postgres => "PostgreSQL",
            ToolId::Caddy => "Caddy",
            ToolId::Mailpit => "Mailpit",
            ToolId::Nginx => "Nginx",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ToolId::Node => "JavaScript runtime with npm, npx, and corepack",
            ToolId::Python => "Standalone relocatable CPython builds (python-build-standalone)",
            ToolId::Php => "Self-contained static PHP CLI binaries & Homebrew PHP versions",
            ToolId::Go => "Official Go toolchain & standard compiler (go, gofmt)",
            ToolId::Bun => "All-in-one fast JavaScript/TypeScript runtime, bundler, and package manager",
            ToolId::Deno => "Secure TypeScript & JavaScript runtime with built-in tooling",
            ToolId::Java => "Eclipse Temurin OpenJDK & Homebrew OpenJDK runtimes",
            ToolId::Pnpm => "Fast, disk-space efficient Node.js package manager",
            ToolId::Yarn => "Modern JavaScript package manager (Yarn Berry / Corepack)",
            ToolId::Composer => "Dependency manager for PHP (official PHAR releases)",
            ToolId::Uv => "Ultra-fast Python package, venv, and project manager by Astral",
            ToolId::Postgres => "Multi-version PostgreSQL binaries & isolated local database clusters",
            ToolId::Caddy => "Modern local HTTP/HTTPS web server & reverse proxy service",
            ToolId::Mailpit => "Local SMTP server & web inbox UI for testing application emails",
            ToolId::Nginx => "High-performance local HTTP web server & reverse proxy (Homebrew)",
        }
    }

    pub fn category(self) -> &'static str {
        match self {
            ToolId::Node
            | ToolId::Python
            | ToolId::Php
            | ToolId::Go
            | ToolId::Bun
            | ToolId::Deno
            | ToolId::Java => "runtime",
            ToolId::Pnpm | ToolId::Yarn | ToolId::Composer | ToolId::Uv => "package-manager",
            ToolId::Postgres | ToolId::Caddy | ToolId::Mailpit | ToolId::Nginx => "service",
        }
    }

    pub fn is_service(self) -> bool {
        self.category() == "service"
    }

    pub fn primary_binaries(self) -> &'static [&'static str] {
        match self {
            ToolId::Node => &["node", "npm", "npx", "corepack"],
            ToolId::Python => &["python", "python3", "pip", "pip3"],
            ToolId::Php => &["php"],
            ToolId::Go => &["go", "gofmt"],
            ToolId::Bun => &["bun", "bunx"],
            ToolId::Deno => &["deno"],
            ToolId::Java => &["java", "javac", "jar", "jshell"],
            ToolId::Pnpm => &["pnpm"],
            ToolId::Yarn => &["yarn"],
            ToolId::Composer => &["composer"],
            ToolId::Uv => &["uv", "uvx"],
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
            ToolId::Caddy => &["caddy"],
            ToolId::Mailpit => &["mailpit"],
            ToolId::Nginx => &["nginx"],
        }
    }

    pub fn version_files(self) -> &'static [&'static str] {
        match self {
            ToolId::Node => &[".manage-apps.toml", ".tool-versions", ".node-version", ".nvmrc"],
            ToolId::Python => &[".manage-apps.toml", ".tool-versions", ".python-version"],
            ToolId::Php => &[".manage-apps.toml", ".tool-versions", ".php-version"],
            ToolId::Go => &[".manage-apps.toml", ".tool-versions", ".go-version", "go.mod"],
            ToolId::Bun => &[".manage-apps.toml", ".tool-versions", ".bun-version"],
            ToolId::Deno => &[".manage-apps.toml", ".tool-versions", ".deno-version"],
            ToolId::Java => &[".manage-apps.toml", ".tool-versions", ".java-version"],
            ToolId::Pnpm => &[".manage-apps.toml", ".tool-versions", "package.json"],
            ToolId::Yarn => &[".manage-apps.toml", ".tool-versions", "package.json"],
            ToolId::Composer => &[".manage-apps.toml", ".tool-versions"],
            ToolId::Uv => &[".manage-apps.toml", ".tool-versions"],
            ToolId::Postgres | ToolId::Caddy | ToolId::Mailpit | ToolId::Nginx => {
                &[".manage-apps.toml", ".tool-versions"]
            }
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
            is_service: self.is_service(),
            supports_remote_install: self != ToolId::Nginx,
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
            "python" | "python3" | "py" => Ok(ToolId::Python),
            "php" => Ok(ToolId::Php),
            "go" | "golang" => Ok(ToolId::Go),
            "bun" => Ok(ToolId::Bun),
            "deno" => Ok(ToolId::Deno),
            "java" | "jdk" | "openjdk" => Ok(ToolId::Java),
            "pnpm" => Ok(ToolId::Pnpm),
            "yarn" => Ok(ToolId::Yarn),
            "composer" => Ok(ToolId::Composer),
            "uv" => Ok(ToolId::Uv),
            "postgres" | "postgresql" | "pg" => Ok(ToolId::Postgres),
            "caddy" => Ok(ToolId::Caddy),
            "mailpit" => Ok(ToolId::Mailpit),
            "nginx" => Ok(ToolId::Nginx),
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
    pub supports_remote_install: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    TarGz,
    SingleBinaryInTarGz { binary_name: &'static str },
    BinariesInTarGz { binaries: &'static [&'static str] },
    SingleBinaryInZip { binary_name: &'static str },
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

    /// Optional hook executed right after extraction into `install_dir`.
    fn post_install(&self, _install_dir: &Path) -> Result<()> {
        Ok(())
    }
}

pub fn provider_for(tool: ToolId) -> Box<dyn ToolProvider> {
    match tool {
        ToolId::Node => Box::new(node::NodeProvider),
        ToolId::Python => Box::new(python::PythonProvider),
        ToolId::Php => Box::new(php::PhpProvider),
        ToolId::Go => Box::new(go::GoProvider),
        ToolId::Bun => Box::new(bun::BunProvider),
        ToolId::Deno => Box::new(deno::DenoProvider),
        ToolId::Java => Box::new(java::JavaProvider),
        ToolId::Pnpm => Box::new(pnpm::PnpmProvider),
        ToolId::Yarn => Box::new(yarn::YarnProvider),
        ToolId::Composer => Box::new(composer::ComposerProvider),
        ToolId::Uv => Box::new(uv::UvProvider),
        ToolId::Postgres => Box::new(postgres::PostgresProvider),
        ToolId::Caddy => Box::new(caddy::CaddyProvider),
        ToolId::Mailpit => Box::new(mailpit::MailpitProvider),
        ToolId::Nginx => Box::new(nginx::NginxProvider),
    }
}
