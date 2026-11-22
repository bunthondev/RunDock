use crate::error::Result;
use crate::platform::Platform;
use crate::providers::{ArchiveKind, RemoteVersion, ToolId, ToolProvider};
use crate::version;
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;

pub struct GoProvider;

#[derive(Debug, Deserialize)]
struct GoRelease {
    version: String,
    stable: bool,
    files: Vec<GoFile>,
}

#[derive(Debug, Deserialize)]
struct GoFile {
    filename: String,
    os: String,
    arch: String,
    kind: String,
    size: Option<u64>,
}

#[async_trait]
impl ToolProvider for GoProvider {
    fn id(&self) -> ToolId {
        ToolId::Go
    }

    async fn fetch_remote_versions(
        &self,
        client: &Client,
        platform: Platform,
    ) -> Result<Vec<RemoteVersion>> {
        let (go_os, go_arch) = platform.go_platform()?;

        let releases: Vec<GoRelease> = client
            .get("https://go.dev/dl/?mode=json&include=all")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let mut versions = Vec::new();
        for rel in releases {
            if !rel.stable {
                continue;
            }
            let Some(file) = rel
                .files
                .iter()
                .find(|f| f.os == go_os && f.arch == go_arch && f.kind == "archive")
            else {
                continue;
            };
            let ver = rel
                .version
                .strip_prefix("go")
                .unwrap_or(&rel.version)
                .to_string();
            let download_url = format!("https://go.dev/dl/{}", file.filename);
            versions.push(RemoteVersion {
                version: ver,
                download_url,
                filename: file.filename.clone(),
                lts: None,
                released_at: None,
                size_bytes: file.size,
                prerelease: false,
            });
            if versions.len() >= 45 {
                break;
            }
        }

        versions.sort_by(|a, b| version::compare_desc(&a.version, &b.version));
        Ok(versions)
    }

    fn archive_kind(&self, _remote: &RemoteVersion) -> ArchiveKind {
        ArchiveKind::TarGz
    }
}
