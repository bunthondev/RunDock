use crate::error::Result;
use crate::platform::Platform;
use crate::providers::{ArchiveKind, RemoteVersion, ToolId, ToolProvider};
use async_trait::async_trait;
use reqwest::Client;

/// Nginx does not publish official prebuilt macOS tarballs; ManageApps discovers
/// existing Homebrew Nginx installations and provides isolated local service control.
pub struct NginxProvider;

#[async_trait]
impl ToolProvider for NginxProvider {
    fn id(&self) -> ToolId {
        ToolId::Nginx
    }

    async fn fetch_remote_versions(
        &self,
        _client: &Client,
        _platform: Platform,
    ) -> Result<Vec<RemoteVersion>> {
        Ok(Vec::new())
    }

    fn archive_kind(&self, _remote: &RemoteVersion) -> ArchiveKind {
        ArchiveKind::SingleBinaryInTarGz {
            binary_name: "nginx",
        }
    }
}
