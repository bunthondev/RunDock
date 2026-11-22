pub mod config;
pub mod discovery;
pub mod download;
pub mod error;
pub mod manager;
pub mod paths;
pub mod platform;
pub mod postgres;
pub mod providers;
pub mod shims;
pub mod tips;
pub mod version;

pub use config::{GlobalConfig, ProjectConfig, ProjectEntry};
pub use discovery::InstallSource;
pub use error::{Error, Result};
pub use manager::{
    ActiveToolStatus, DoctorReport, InstallProgress, ProjectSummary, ToolManager,
    ToolOverview,
};
pub use paths::AppPaths;
pub use platform::{Arch, Os, Platform};
pub use postgres::{PostgresServiceStatus, PostgresVersionConfig};
pub use providers::{InstalledVersion, RemoteVersion, ToolId, ToolMetadata};
pub use tips::ToolTip;
