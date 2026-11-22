use crate::error::Result;
use crate::platform::Platform;
use crate::providers::{ArchiveKind, RemoteVersion, ToolId, ToolProvider};
use crate::version;
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;

pub struct ComposerProvider;

#[derive(Debug, Deserialize)]
struct ComposerVersions {
    #[serde(default)]
    stable: Vec<ComposerEntry>,
    #[serde(default, rename = "2.2")]
    lts_22: Vec<ComposerEntry>,
}

#[derive(Debug, Deserialize)]
struct ComposerEntry {
    path: String,
    version: String,
    #[serde(default)]
    lts: bool,
}

#[async_trait]
impl ToolProvider for ComposerProvider {
    fn id(&self) -> ToolId {
        ToolId::Composer
    }

    async fn fetch_remote_versions(
        &self,
        client: &Client,
        _platform: Platform,
    ) -> Result<Vec<RemoteVersion>> {
        let data: ComposerVersions = client
            .get("https://getcomposer.org/versions")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let mut versions = Vec::new();
        for entry in data.stable.into_iter().chain(data.lts_22.into_iter()) {
            let ver = version::normalize(&entry.version);
            if versions.iter().any(|v: &RemoteVersion| v.version == ver) {
                continue;
            }
            let download_url = format!("https://getcomposer.org{}", entry.path);
            let filename = format!("composer-{ver}.phar");
            versions.push(RemoteVersion {
                version: ver,
                download_url,
                filename,
                lts: entry.lts.then(|| "LTS".to_string()),
                released_at: None,
                size_bytes: None,
                prerelease: false,
            });
        }

        versions.sort_by(|a, b| version::compare_desc(&a.version, &b.version));
        Ok(versions)
    }

    fn archive_kind(&self, _remote: &RemoteVersion) -> ArchiveKind {
        ArchiveKind::RawBinary {
            binary_name: "composer",
        }
    }
}
