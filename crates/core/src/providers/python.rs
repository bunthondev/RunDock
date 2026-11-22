use crate::download::github_request;
use crate::error::Result;
use crate::platform::Platform;
use crate::providers::{ArchiveKind, RemoteVersion, ToolId, ToolProvider};
use crate::version;
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

pub struct PythonProvider;

#[derive(Debug, Deserialize)]
struct GhRelease {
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
impl ToolProvider for PythonProvider {
    fn id(&self) -> ToolId {
        ToolId::Python
    }

    async fn fetch_remote_versions(
        &self,
        client: &Client,
        platform: Platform,
    ) -> Result<Vec<RemoteVersion>> {
        let triple = platform.target_triple()?;
        let stripped_suffix = format!("-{triple}-install_only_stripped.tar.gz");
        let regular_suffix = format!("-{triple}-install_only.tar.gz");

        // Fetch the latest 3 releases from astral-sh/python-build-standalone so
        // we pick up every active CPython minor branch (3.9, 3.10, 3.11, 3.12, 3.13, 3.14+).
        let releases: Vec<GhRelease> = github_request(
            client,
            "https://api.github.com/repos/astral-sh/python-build-standalone/releases?per_page=3",
        )
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

        let mut by_version: BTreeMap<String, RemoteVersion> = BTreeMap::new();

        for rel in releases {
            let released_at = rel.published_at.as_deref().map(|s| s.chars().take(10).collect());
            for asset in &rel.assets {
                let is_stripped = asset.name.ends_with(&stripped_suffix);
                let is_regular = !is_stripped && asset.name.ends_with(&regular_suffix);
                if !is_stripped && !is_regular {
                    continue;
                }
                // Asset name pattern: cpython-<VERSION>+<TAG>-<TRIPLE>-install_only[_stripped].tar.gz
                let Some(rest) = asset.name.strip_prefix("cpython-") else {
                    continue;
                };
                let Some((py_ver, _)) = rest.split_once('+') else {
                    continue;
                };
                // Skip pre-release / freethreaded variants with non-standard suffixes
                if py_ver.contains('a') || py_ver.contains('b') || py_ver.contains("rc") {
                    continue;
                }

                let should_insert = match by_version.get(py_ver) {
                    None => true,
                    // Prefer stripped build over non-stripped for the same version
                    Some(existing) => is_stripped && !existing.filename.contains("stripped"),
                };
                if should_insert {
                    by_version.insert(
                        py_ver.to_string(),
                        RemoteVersion {
                            version: py_ver.to_string(),
                            download_url: asset.browser_download_url.clone(),
                            filename: asset.name.clone(),
                            lts: None,
                            released_at: released_at.clone(),
                            size_bytes: asset.size,
                            prerelease: false,
                        },
                    );
                }
            }
        }

        let mut versions: Vec<RemoteVersion> = by_version.into_values().collect();
        versions.sort_by(|a, b| version::compare_desc(&a.version, &b.version));
        Ok(versions)
    }

    fn archive_kind(&self, _remote: &RemoteVersion) -> ArchiveKind {
        ArchiveKind::TarGz
    }

    fn post_install(&self, install_dir: &Path) -> Result<()> {
        let bin_dir = install_dir.join("bin");
        ensure_symlink(&bin_dir, "python3", "python");
        ensure_symlink(&bin_dir, "pip3", "pip");
        Ok(())
    }
}

#[cfg(unix)]
fn ensure_symlink(bin_dir: &Path, existing: &str, alias: &str) {
    let target = bin_dir.join(existing);
    let link = bin_dir.join(alias);
    if target.exists() && !link.exists() {
        let _ = std::os::unix::fs::symlink(existing, &link);
    }
}

#[cfg(not(unix))]
fn ensure_symlink(_bin_dir: &Path, _existing: &str, _alias: &str) {}
