use crate::error::Result;
use crate::platform::Platform;
use crate::providers::{ArchiveKind, RemoteVersion, ToolId, ToolProvider};
use crate::version;
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;

pub struct NodeProvider;

#[derive(Debug, Deserialize)]
struct NodeDistEntry {
    version: String,
    date: Option<String>,
    files: Vec<String>,
    lts: serde_json::Value,
}

#[async_trait]
impl ToolProvider for NodeProvider {
    fn id(&self) -> ToolId {
        ToolId::Node
    }

    async fn fetch_remote_versions(
        &self,
        client: &Client,
        platform: Platform,
    ) -> Result<Vec<RemoteVersion>> {
        let (dist_tuple, file_token) = platform.node_platform()?;
        let ext = if platform.is_windows() { "zip" } else { "tar.gz" };

        let entries: Vec<NodeDistEntry> = client
            .get("https://nodejs.org/dist/index.json")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let mut versions = Vec::new();
        for entry in entries {
            if !entry.files.iter().any(|f| f == file_token) {
                continue;
            }
            let ver = version::normalize(&entry.version);
            // Skip alpha/nightly/rc prereleases in standard listing, or flag them
            let prerelease = ver.contains('-');
            if prerelease {
                continue;
            }
            let lts = match &entry.lts {
                serde_json::Value::String(name) => Some(name.clone()),
                _ => None,
            };
            let filename = format!("node-v{ver}-{dist_tuple}.{ext}");
            let download_url = format!("https://nodejs.org/dist/v{ver}/{filename}");

            versions.push(RemoteVersion {
                version: ver,
                download_url,
                filename,
                lts,
                released_at: entry.date,
                size_bytes: None,
                prerelease,
            });
            // Keep catalog snappy (latest ~80 releases covers Node 18..26+)
            if versions.len() >= 80 {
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
