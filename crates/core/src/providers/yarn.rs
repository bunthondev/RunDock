use crate::error::Result;
use crate::platform::Platform;
use crate::providers::{ArchiveKind, RemoteVersion, ToolId, ToolProvider};
use crate::version;
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use std::collections::BTreeMap;

pub struct YarnProvider;

#[derive(Debug, Deserialize)]
struct NpmPackument {
    versions: BTreeMap<String, NpmVersionEntry>,
}

#[derive(Debug, Deserialize)]
struct NpmVersionEntry {
    dist: NpmDist,
}

#[derive(Debug, Deserialize)]
struct NpmDist {
    tarball: String,
}

#[async_trait]
impl ToolProvider for YarnProvider {
    fn id(&self) -> ToolId {
        ToolId::Yarn
    }

    async fn fetch_remote_versions(
        &self,
        client: &Client,
        _platform: Platform,
    ) -> Result<Vec<RemoteVersion>> {
        let packument: NpmPackument = client
            .get("https://registry.npmjs.org/@yarnpkg/cli-dist")
            .header("Accept", "application/vnd.npm.install-v1+json")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let mut versions: Vec<RemoteVersion> = packument
            .versions
            .into_iter()
            .filter(|(ver, _)| !ver.contains('-'))
            .map(|(ver, entry)| {
                let filename = format!("yarn-{ver}.tgz");
                RemoteVersion {
                    version: ver,
                    download_url: entry.dist.tarball,
                    filename,
                    lts: None,
                    released_at: None,
                    size_bytes: None,
                    prerelease: false,
                }
            })
            .collect();

        versions.sort_by(|a, b| version::compare_desc(&a.version, &b.version));
        versions.truncate(50);
        Ok(versions)
    }

    fn archive_kind(&self, _remote: &RemoteVersion) -> ArchiveKind {
        ArchiveKind::SingleBinaryInTarGz {
            binary_name: "yarn.js",
        }
    }
}
