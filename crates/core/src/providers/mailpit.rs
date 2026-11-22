use crate::download::github_request;
use crate::error::Result;
use crate::platform::Platform;
use crate::providers::{ArchiveKind, RemoteVersion, ToolId, ToolProvider};
use crate::version;
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;

pub struct MailpitProvider;

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    prerelease: bool,
    draft: bool,
    published_at: Option<String>,
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: Option<u64>,
}

#[async_trait]
impl ToolProvider for MailpitProvider {
    fn id(&self) -> ToolId {
        ToolId::Mailpit
    }

    async fn fetch_remote_versions(
        &self,
        client: &Client,
        platform: Platform,
    ) -> Result<Vec<RemoteVersion>> {
        let asset_name = platform.mailpit_asset_name()?;

        let releases: Vec<GhRelease> = github_request(
            client,
            "https://api.github.com/repos/axllent/mailpit/releases?per_page=30",
        )
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

        let mut versions = Vec::new();
        for rel in releases {
            if rel.draft || rel.prerelease || !rel.tag_name.starts_with('v') {
                continue;
            }
            let ver = version::normalize(&rel.tag_name);
            if ver.contains('-') {
                continue;
            }
            let Some(asset) = rel.assets.iter().find(|a| a.name == asset_name) else {
                continue;
            };
            versions.push(RemoteVersion {
                version: ver,
                download_url: asset.browser_download_url.clone(),
                filename: asset.name.clone(),
                lts: None,
                released_at: rel.published_at.map(|s| s.chars().take(10).collect()),
                size_bytes: asset.size,
                prerelease: false,
            });
        }

        versions.sort_by(|a, b| version::compare_desc(&a.version, &b.version));
        Ok(versions)
    }

    fn archive_kind(&self, _remote: &RemoteVersion) -> ArchiveKind {
        ArchiveKind::SingleBinaryInTarGz {
            binary_name: "mailpit",
        }
    }
}
