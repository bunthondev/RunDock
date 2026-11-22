pub mod config;
pub mod discovery;
pub mod download;
pub mod error;
pub mod manager;
pub mod paths;
pub mod platform;
pub mod ports;
pub mod postgres;
pub mod providers;
pub mod services;
pub mod shims;
pub mod tips;
pub mod version;

pub use config::{GlobalConfig, ProjectConfig, ProjectEntry, SetupSnapshot};
pub use discovery::InstallSource;
pub use error::{Error, Result};
pub use manager::{
    ActiveToolStatus, DoctorReport, InstallProgress, ProjectSummary, ToolManager,
    ToolOverview, UninstallPlan,
};
pub use paths::AppPaths;
pub use platform::{Arch, Os, Platform};
pub use ports::ListeningPort;
pub use postgres::{PostgresServiceStatus, PostgresVersionConfig};
pub use providers::{InstalledVersion, RemoteVersion, ToolId, ToolMetadata};
pub use services::{LocalServiceStatus, ServiceConfig};
pub use tips::ToolTip;
