use std::path::PathBuf;
use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("unsupported platform: {0}")]
    UnsupportedPlatform(String),

    #[error("unknown tool: {0}")]
    UnknownTool(String),

    #[error("version '{version}' for {tool} not found")]
    VersionNotFound { tool: String, version: String },

    #[error("version '{version}' for {tool} is not installed")]
    VersionNotInstalled { tool: String, version: String },

    #[error("no active version configured for {tool}")]
    NoActiveVersion { tool: String },

    #[error("invalid archive or unexpected layout: {0}")]
    InvalidArchive(String),

    #[error("filesystem error at {}: {source}", path.display())]
    IoPath {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("json parse error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("toml parse error: {0}")]
    TomlDe(#[from] toml::de::Error),

    #[error("toml serialize error: {0}")]
    TomlSer(#[from] toml::ser::Error),

    #[error("command failed ({cmd}): {message}")]
    CommandFailed { cmd: String, message: String },

    #[error("{0}")]
    Other(String),
}
