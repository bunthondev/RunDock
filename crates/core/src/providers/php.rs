use crate::error::Result;
use crate::platform::Platform;
use crate::providers::{ArchiveKind, RemoteVersion, ToolId, ToolProvider};
use crate::version;
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;

pub struct PhpProvider;

#[derive(Debug, Deserialize)]
struct StaticPhpEntry {
    is_dir: bool,
    full_path: String,
    name: String,
    last_modified: Option<String>,
}

#[async_trait]
impl ToolProvider for PhpProvider {
    fn id(&self) -> ToolId {
        ToolId::Php
    }

    async fn fetch_remote_versions(
        &self,
        client: &Client,
        platform: Platform,
    ) -> Result<Vec<RemoteVersion>> {
        let plat = platform.php_platform()?;
        let suffix = format!("-cli-{plat}.tar.gz");

        let entries: Vec<StaticPhpEntry> = client
            .get("https://dl.static-php.dev/static-php-cli/common/?format=json")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let mut versions = Vec::new();
        for entry in entries {
            if entry.is_dir {
                continue;
            }
            if !entry.name.starts_with("php-") || !entry.name.ends_with(&suffix) {
                continue;
            }
            let ver = &entry.name["php-".len()..entry.name.len() - suffix.len()];
            if ver.is_empty() || ver.contains('-') {
                continue;
            }
            let download_url = format!("https://dl.static-php.dev{}", entry.full_path);
            let released_at = entry
                .last_modified
                .as_deref()
                .map(|s| s.chars().take(10).collect());

            versions.push(RemoteVersion {
                version: ver.to_string(),
                download_url,
                filename: entry.name,
                lts: None,
                released_at,
                size_bytes: None,
                prerelease: false,
            });
        }

        versions.sort_by(|a, b| version::compare_desc(&a.version, &b.version));
        Ok(versions)
    }

    fn archive_kind(&self, _remote: &RemoteVersion) -> ArchiveKind {
        ArchiveKind::SingleBinaryInTarGz { binary_name: "php" }
    }
}
