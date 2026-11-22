use crate::download::github_request;
use crate::error::Result;
use crate::platform::Platform;
use crate::providers::{ArchiveKind, RemoteVersion, ToolId, ToolProvider};
use crate::version;
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;

pub struct PnpmProvider;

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
impl ToolProvider for PnpmProvider {
    fn id(&self) -> ToolId {
        ToolId::Pnpm
    }

    async fn fetch_remote_versions(
        &self,
        client: &Client,
        platform: Platform,
    ) -> Result<Vec<RemoteVersion>> {
        let (tar_token, raw_token) = platform.pnpm_platform()?;
        let tar_asset_name = format!("pnpm-{tar_token}");
        let raw_asset_name = format!("pnpm-{raw_token}");

        let releases: Vec<GhRelease> = github_request(
            client,
            "https://api.github.com/repos/pnpm/pnpm/releases?per_page=60",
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
            // Prefer modern tar.gz asset (v11+/v12+), fall back to legacy raw binary (v9/v10)
            let asset = rel
                .assets
                .iter()
                .find(|a| a.name == tar_asset_name)
                .or_else(|| rel.assets.iter().find(|a| a.name == raw_asset_name));

            let Some(asset) = asset else {
                continue;
            };

            versions.push(RemoteVersion {
                version: ver,
                download_url: asset.browser_download_url.clone(),
                filename: asset.name.clone(),
                lts: None,
                released_at: rel.published_at.map(|s| s.chars().take(10).collect()),
                size_bytes: asset.size,
                prerelease: rel.prerelease,
            });
        }

        versions.sort_by(|a, b| version::compare_desc(&a.version, &b.version));
        Ok(versions)
    }

    fn archive_kind(&self, remote: &RemoteVersion) -> ArchiveKind {
        if remote.filename.ends_with(".tar.gz") {
            ArchiveKind::SingleBinaryInTarGz {
                binary_name: "pnpm",
            }
        } else {
            ArchiveKind::RawBinary {
                binary_name: "pnpm",
            }
        }
    }
}
