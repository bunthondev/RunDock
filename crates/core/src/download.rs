use crate::error::{Error, Result};
use crate::providers::ArchiveKind;
use flate2::read::GzDecoder;
use futures_util::StreamExt;
use reqwest::Client;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use tar::Archive;

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub stage: String,
    pub downloaded: u64,
    pub total: Option<u64>,
}

pub fn build_http_client() -> Result<Client> {
    let client = Client::builder()
        .user_agent(concat!("manage-apps/", env!("CARGO_PKG_VERSION")))
        .build()?;
    Ok(client)
}

pub fn github_request(client: &Client, url: &str) -> reqwest::RequestBuilder {
    let mut req = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Ok(token) = std::env::var("GITHUB_TOKEN") {
        let trimmed = token.trim();
        if !trimmed.is_empty() {
            req = req.bearer_auth(trimmed);
        }
    }
    req
}

/// Downloads `url` into `dest_file` with streaming progress callback.
pub async fn download_file<F>(
    client: &Client,
    url: &str,
    dest_file: &Path,
    mut on_progress: F,
) -> Result<()>
where
    F: FnMut(DownloadProgress),
{
    if let Some(parent) = dest_file.parent() {
        fs::create_dir_all(parent).map_err(|source| Error::IoPath {
            path: parent.to_path_buf(),
            source,
        })?;
    }

    let response = client.get(url).send().await?.error_for_status()?;
    let total = response.content_length();
    let mut file = File::create(dest_file).map_err(|source| Error::IoPath {
        path: dest_file.to_path_buf(),
        source,
    })?;

    let mut downloaded: u64 = 0;
    let mut last_reported: u64 = 0;
    let mut stream = response.bytes_stream();

    on_progress(DownloadProgress {
        stage: "downloading".into(),
        downloaded: 0,
        total,
    });

    while let Some(chunk) = stream.next().await {
        let bytes = chunk?;
        file.write_all(&bytes)?;
        downloaded += bytes.len() as u64;
        // Throttle callbacks (~128 KiB intervals) so GUI/CLI stay responsive
        if downloaded - last_reported >= 131_072 || total == Some(downloaded) {
            last_reported = downloaded;
            on_progress(DownloadProgress {
                stage: "downloading".into(),
                downloaded,
                total,
            });
        }
    }
    file.flush()?;
    Ok(())
}

/// Extracts/places downloaded artifact into `staging_dir` so that executables
/// live cleanly under `<staging_dir>/bin/`.
pub fn unpack_to_staging(
    downloaded_file: &Path,
    staging_dir: &Path,
    kind: ArchiveKind,
) -> Result<()> {
    if staging_dir.exists() {
        fs::remove_dir_all(staging_dir)?;
    }
    fs::create_dir_all(staging_dir)?;

    match kind {
        ArchiveKind::TarGz => {
            let raw_dir = staging_dir.join("_raw");
            fs::create_dir_all(&raw_dir)?;
            extract_tar_gz(downloaded_file, &raw_dir)?;

            // Determine actual root (either raw_dir itself if it contains `bin/`,
            // or a single unwrapped top-level directory).
            let effective_root = find_effective_root(&raw_dir)?;
            move_dir_contents(&effective_root, staging_dir)?;
            let _ = fs::remove_dir_all(&raw_dir);
        }
        ArchiveKind::SingleBinaryInTarGz { binary_name } => {
            let raw_dir = staging_dir.join("_raw");
            fs::create_dir_all(&raw_dir)?;
            extract_tar_gz(downloaded_file, &raw_dir)?;

            let found = find_file_recursive(&raw_dir, binary_name).ok_or_else(|| {
                Error::InvalidArchive(format!(
                    "expected binary '{binary_name}' inside downloaded archive"
                ))
            })?;
            let bin_dir = staging_dir.join("bin");
            fs::create_dir_all(&bin_dir)?;
            let target = bin_dir.join(binary_name);
            fs::rename(&found, &target).or_else(|_| fs::copy(&found, &target).map(|_| ()))?;
            set_executable(&target)?;
            let _ = fs::remove_dir_all(&raw_dir);
        }
        ArchiveKind::BinariesInTarGz { binaries } => {
            let raw_dir = staging_dir.join("_raw");
            fs::create_dir_all(&raw_dir)?;
            extract_tar_gz(downloaded_file, &raw_dir)?;

            let bin_dir = staging_dir.join("bin");
            fs::create_dir_all(&bin_dir)?;
            let mut extracted_any = false;
            for &binary_name in binaries {
                if let Some(found) = find_file_recursive(&raw_dir, binary_name) {
                    let target = bin_dir.join(binary_name);
                    fs::rename(&found, &target)
                        .or_else(|_| fs::copy(&found, &target).map(|_| ()))?;
                    set_executable(&target)?;
                    extracted_any = true;
                }
            }
            if !extracted_any {
                return Err(Error::InvalidArchive(format!(
                    "none of expected binaries ({}) found inside archive",
                    binaries.join(", ")
                )));
            }
            let _ = fs::remove_dir_all(&raw_dir);
        }
        ArchiveKind::SingleBinaryInZip { binary_name } => {
            let raw_dir = staging_dir.join("_raw");
            fs::create_dir_all(&raw_dir)?;
            extract_zip(downloaded_file, &raw_dir)?;

            let found = find_file_recursive(&raw_dir, binary_name).ok_or_else(|| {
                Error::InvalidArchive(format!(
                    "expected binary '{binary_name}' inside downloaded zip archive"
                ))
            })?;
            let bin_dir = staging_dir.join("bin");
            fs::create_dir_all(&bin_dir)?;
            let target = bin_dir.join(binary_name);
            fs::rename(&found, &target).or_else(|_| fs::copy(&found, &target).map(|_| ()))?;
            set_executable(&target)?;
            let _ = fs::remove_dir_all(&raw_dir);
        }
        ArchiveKind::RawBinary { binary_name } => {
            let bin_dir = staging_dir.join("bin");
            fs::create_dir_all(&bin_dir)?;
            let target = bin_dir.join(binary_name);
            fs::rename(downloaded_file, &target)
                .or_else(|_| fs::copy(downloaded_file, &target).map(|_| ()))?;
            set_executable(&target)?;
        }
    }

    Ok(())
}

fn extract_tar_gz(archive_path: &Path, dest: &Path) -> Result<()> {
    let file = File::open(archive_path).map_err(|source| Error::IoPath {
        path: archive_path.to_path_buf(),
        source,
    })?;
    let gz = GzDecoder::new(file);
    let mut archive = Archive::new(gz);
    archive.set_preserve_permissions(true);
    archive.unpack(dest)?;
    Ok(())
}

fn extract_zip(archive_path: &Path, dest: &Path) -> Result<()> {
    let file = File::open(archive_path).map_err(|source| Error::IoPath {
        path: archive_path.to_path_buf(),
        source,
    })?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| Error::InvalidArchive(format!("failed to open zip archive: {e}")))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| Error::InvalidArchive(format!("corrupt zip entry: {e}")))?;
        let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = dest.join(rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = File::create(&out_path)?;
            std::io::copy(&mut entry, &mut out)?;
            #[cfg(unix)]
            if let Some(mode) = entry.unix_mode() {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&out_path, fs::Permissions::from_mode(mode));
            }
        }
    }
    Ok(())
}

fn find_effective_root(raw_dir: &Path) -> Result<PathBuf> {
    if raw_dir.join("bin").is_dir() {
        return Ok(raw_dir.to_path_buf());
    }
    let entries: Vec<PathBuf> = fs::read_dir(raw_dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| !n.starts_with('.'))
                .unwrap_or(true)
        })
        .collect();

    if entries.len() == 1 && entries[0].is_dir() {
        // Handle macOS JDK bundles (`jdk-21.x/Contents/Home/bin`)
        let mac_home = entries[0].join("Contents").join("Home");
        if mac_home.join("bin").is_dir() {
            return Ok(mac_home);
        }
        return Ok(entries[0].clone());
    }
    Ok(raw_dir.to_path_buf())
}

fn move_dir_contents(from: &Path, to: &Path) -> Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if dst.exists() {
            if dst.is_dir() {
                fs::remove_dir_all(&dst)?;
            } else {
                fs::remove_file(&dst)?;
            }
        }
        fs::rename(&src, &dst)?;
    }
    Ok(())
}

fn find_file_recursive(dir: &Path, name: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && path.file_name().and_then(|n| n.to_str()) == Some(name) {
            return Some(path);
        }
        if path.is_dir()
            && let Some(found) = find_file_recursive(&path, name)
        {
            return Some(found);
        }
    }
    None
}

#[cfg(unix)]
pub fn set_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = fs::metadata(path)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms)?;
    Ok(())
}

#[cfg(not(unix))]
pub fn set_executable(_path: &Path) -> Result<()> {
    Ok(())
}

/// Atomically moves a staged install directory into its final `dest_dir`.
pub fn commit_staging(staging_dir: &Path, dest_dir: &Path) -> Result<()> {
    if let Some(parent) = dest_dir.parent() {
        fs::create_dir_all(parent)?;
    }
    if dest_dir.exists() {
        fs::remove_dir_all(dest_dir)?;
    }
    fs::rename(staging_dir, dest_dir)?;
    Ok(())
}
