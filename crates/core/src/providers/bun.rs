use crate::download::github_request;
use crate::error::Result;
use crate::platform::Platform;
use crate::providers::{ArchiveKind, RemoteVersion, ToolId, ToolProvider};
use crate::version;
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use std::path::Path;

pub struct BunProvider;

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
impl ToolProvider for BunProvider {
    fn id(&self) -> ToolId {
        ToolId::Bun
    }

    async fn fetch_remote_versions(
        &self,
        client: &Client,
        platform: Platform,
    ) -> Result<Vec<RemoteVersion>> {
        let asset_name = platform.bun_asset_name()?;

        let releases: Vec<GhRelease> = github_request(
            client,
            "https://api.github.com/repos/oven-sh/bun/releases?per_page=40",
        )
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

        let mut versions = Vec::new();
        for rel in releases {
            if rel.draft || rel.prerelease {
                continue;
            }
            let raw_ver = rel.tag_name.strip_prefix("bun-v").unwrap_or(&rel.tag_name);
            let ver = version::normalize(raw_ver);
            if ver.contains('-') || !ver.chars().next().is_some_and(|c| c.is_ascii_digit()) {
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
        ArchiveKind::SingleBinaryInZip { binary_name: "bun" }
    }

    fn post_install(&self, install_dir: &Path) -> Result<()> {
        #[cfg(unix)]
        {
            let bin_dir = install_dir.join("bin");
            let bun = bin_dir.join("bun");
            let bunx = bin_dir.join("bunx");
            if bun.exists() && !bunx.exists() {
                let _ = std::os::unix::fs::symlink("bun", &bunx);
            }
        }
        #[cfg(not(unix))]
        let _ = install_dir;
        Ok(())
    }
}
