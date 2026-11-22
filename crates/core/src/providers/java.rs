use crate::error::Result;
use crate::platform::Platform;
use crate::providers::{ArchiveKind, RemoteVersion, ToolId, ToolProvider};
use crate::version;
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;

pub struct JavaProvider;

#[derive(Debug, Deserialize)]
struct AdoptiumRelease {
    release_name: String,
    timestamp: Option<String>,
    version_data: AdoptiumVersionData,
    binaries: Vec<AdoptiumBinary>,
}

#[derive(Debug, Deserialize)]
struct AdoptiumVersionData {
    major: u32,
    semver: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AdoptiumBinary {
    package: Option<AdoptiumPackage>,
}

#[derive(Debug, Deserialize)]
struct AdoptiumPackage {
    name: String,
    link: String,
    size: Option<u64>,
}

#[async_trait]
impl ToolProvider for JavaProvider {
    fn id(&self) -> ToolId {
        ToolId::Java
    }

    async fn fetch_remote_versions(
        &self,
        client: &Client,
        platform: Platform,
    ) -> Result<Vec<RemoteVersion>> {
        let (os, arch) = platform.adoptium_platform()?;
        // Query LTS & current major JDK lines in parallel
        let majors: &[(u32, Option<&str>)] = &[
            (25, Some("LTS")),
            (21, Some("LTS")),
            (17, Some("LTS")),
            (11, Some("LTS")),
        ];

        let mut handles = Vec::new();
        for &(major, lts_label) in majors {
            let url = format!(
                "https://api.adoptium.net/v3/assets/feature_releases/{major}/ga?architecture={arch}&image_type=jdk&os={os}&page_size=4"
            );
            let client = client.clone();
            handles.push(tokio::spawn(async move {
                let res = client.get(&url).send().await;
                let Ok(resp) = res else {
                    return Vec::new();
                };
                let Ok(resp) = resp.error_for_status() else {
                    return Vec::new();
                };
                let Ok(releases) = resp.json::<Vec<AdoptiumRelease>>().await else {
                    return Vec::new();
                };
                let mut out = Vec::new();
                for rel in releases {
                    let Some(pkg) = rel.binaries.into_iter().find_map(|b| b.package) else {
                        continue;
                    };
                    if !pkg.name.ends_with(".tar.gz") {
                        continue;
                    }
                    let ver = rel
                        .version_data
                        .semver
                        .as_deref()
                        .and_then(|s| s.split('+').next())
                        .map(String::from)
                        .unwrap_or_else(|| {
                            rel.release_name
                                .trim_start_matches("jdk-")
                                .split('+')
                                .next()
                                .unwrap_or(&rel.release_name)
                                .to_string()
                        });
                    out.push(RemoteVersion {
                        version: ver,
                        download_url: pkg.link,
                        filename: pkg.name,
                        lts: lts_label.map(|l| format!("JDK {} {l}", rel.version_data.major)),
                        released_at: rel.timestamp.map(|s| s.chars().take(10).collect()),
                        size_bytes: pkg.size,
                        prerelease: false,
                    });
                }
                out
            }));
        }

        let mut versions = Vec::new();
        for h in handles {
            if let Ok(chunk) = h.await {
                versions.extend(chunk);
            }
        }
        versions.sort_by(|a, b| version::compare_desc(&a.version, &b.version));
        versions.dedup_by(|a, b| a.version == b.version);
        Ok(versions)
    }

    fn archive_kind(&self, _remote: &RemoteVersion) -> ArchiveKind {
        ArchiveKind::TarGz
    }
}
