use crate::download::github_request;
use crate::error::Result;
use crate::platform::Platform;
use crate::providers::{ArchiveKind, RemoteVersion, ToolId, ToolProvider};
use crate::version;
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;

pub struct PostgresProvider;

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
impl ToolProvider for PostgresProvider {
    fn id(&self) -> ToolId {
        ToolId::Postgres
    }

    async fn fetch_remote_versions(
        &self,
        client: &Client,
        platform: Platform,
    ) -> Result<Vec<RemoteVersion>> {
        let triple = platform.target_triple()?;
        let suffix = format!("-{triple}.tar.gz");

        let releases: Vec<GhRelease> = github_request(
            client,
            "https://api.github.com/repos/theseus-rs/postgresql-binaries/releases?per_page=60",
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
            let ver = version::normalize(&rel.tag_name);
            let expected_name = format!("postgresql-{ver}{suffix}");
            let asset = rel.assets.iter().find(|a| a.name == expected_name);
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

    fn archive_kind(&self, _remote: &RemoteVersion) -> ArchiveKind {
        ArchiveKind::TarGz
    }
}
