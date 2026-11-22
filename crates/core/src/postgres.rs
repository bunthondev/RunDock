use crate::config::GlobalConfig;
use crate::error::{Error, Result};
use crate::paths::AppPaths;
use crate::providers::ToolId;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostgresVersionConfig {
    pub port: u16,
    pub superuser: String,
}

impl Default for PostgresVersionConfig {
    fn default() -> Self {
        Self {
            port: 5432,
            superuser: "postgres".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostgresServiceStatus {
    pub version: String,
    pub initialized: bool,
    pub running: bool,
    pub pid: Option<u32>,
    pub port: u16,
    pub superuser: String,
    pub data_dir: String,
    pub log_file: String,
    pub connection_url: String,
}

pub fn get_version_config(config: &GlobalConfig, version: &str) -> PostgresVersionConfig {
    if let Some(cfg) = config.postgres.get(version) {
        return cfg.clone();
    }
    // Derive a deterministic, collision-resistant default port per major version:
    // PG 17 -> 5432 (or 5417? Standard 5432 for first configured, user can customize anytime).
    PostgresVersionConfig::default()
}

pub fn set_port(
    paths: &AppPaths,
    config: &mut GlobalConfig,
    version: &str,
    port: u16,
) -> Result<PostgresVersionConfig> {
    let entry = config
        .postgres
        .entry(version.to_string())
        .or_default();
    entry.port = port;
    let cloned = entry.clone();
    config.save(paths)?;
    Ok(cloned)
}

pub fn status(
    paths: &AppPaths,
    config: &GlobalConfig,
    version: &str,
) -> Result<PostgresServiceStatus> {
    let pg_cfg = get_version_config(config, version);
    let data_dir = paths.postgres_data_dir(version);
    let log_file = paths.postgres_log_file(version);
    let initialized = data_dir.join("PG_VERSION").is_file();

    let (running, pid) = if initialized {
        check_pg_ctl_status(paths, version, &data_dir)
    } else {
        (false, None)
    };

    Ok(PostgresServiceStatus {
        version: version.to_string(),
        initialized,
        running,
        pid,
        port: pg_cfg.port,
        superuser: pg_cfg.superuser.clone(),
        data_dir: data_dir.to_string_lossy().to_string(),
        log_file: log_file.to_string_lossy().to_string(),
        connection_url: format!(
            "postgresql://{}@127.0.0.1:{}/postgres",
            pg_cfg.superuser, pg_cfg.port
        ),
    })
}

pub fn init_cluster(
    paths: &AppPaths,
    config: &mut GlobalConfig,
    version: &str,
    port: Option<u16>,
) -> Result<PostgresServiceStatus> {
    paths.ensure_layout()?;
    let bin_dir = ensure_pg_bin_dir(paths, version)?;
    let initdb = bin_dir.join("initdb");
    if !initdb.is_file() {
        return Err(Error::Other(format!(
            "initdb not found at {}",
            initdb.display()
        )));
    }

    if let Some(p) = port {
        set_port(paths, config, version, p)?;
    } else if !config.postgres.contains_key(version) {
        let chosen = pick_next_port(config);
        set_port(paths, config, version, chosen)?;
    }

    let pg_cfg = get_version_config(config, version);
    let data_dir = paths.postgres_data_dir(version);
    if data_dir.join("PG_VERSION").is_file() {
        return status(paths, config, version);
    }

    fs::create_dir_all(&data_dir)?;
    let output = Command::new(&initdb)
        .arg("-D")
        .arg(&data_dir)
        .arg("-U")
        .arg(&pg_cfg.superuser)
        .arg("--encoding=UTF8")
        .arg("--auth=trust")
        .env("LC_ALL", "C")
        .output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(Error::CommandFailed {
            cmd: "initdb".into(),
            message: format!("{stderr}\n{stdout}").trim().to_string(),
        });
    }

    status(paths, config, version)
}

pub fn start_cluster(
    paths: &AppPaths,
    config: &mut GlobalConfig,
    version: &str,
) -> Result<PostgresServiceStatus> {
    paths.ensure_layout()?;
    let bin_dir = ensure_pg_bin_dir(paths, version)?;
    let data_dir = paths.postgres_data_dir(version);
    if !data_dir.join("PG_VERSION").is_file() {
        init_cluster(paths, config, version, None)?;
    }

    let current = status(paths, config, version)?;
    if current.running {
        return Ok(current);
    }

    let pg_cfg = get_version_config(config, version);
    let log_file = paths.postgres_log_file(version);
    let pg_ctl = bin_dir.join("pg_ctl");

    let output = Command::new(&pg_ctl)
        .arg("-D")
        .arg(&data_dir)
        .arg("-l")
        .arg(&log_file)
        .arg("-o")
        .arg(format!("-p {} -k /tmp", pg_cfg.port))
        .arg("start")
        .output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(Error::CommandFailed {
            cmd: "pg_ctl start".into(),
            message: format!("{stderr}\n{stdout}").trim().to_string(),
        });
    }

    status(paths, config, version)
}

pub fn stop_cluster(
    paths: &AppPaths,
    config: &GlobalConfig,
    version: &str,
) -> Result<PostgresServiceStatus> {
    let bin_dir = ensure_pg_bin_dir(paths, version)?;
    let data_dir = paths.postgres_data_dir(version);
    if !data_dir.join("PG_VERSION").is_file() {
        return status(paths, config, version);
    }

    let current = status(paths, config, version)?;
    if !current.running {
        return Ok(current);
    }

    let pg_ctl = bin_dir.join("pg_ctl");
    let output = Command::new(&pg_ctl)
        .arg("-D")
        .arg(&data_dir)
        .arg("-m")
        .arg("fast")
        .arg("stop")
        .output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(Error::CommandFailed {
            cmd: "pg_ctl stop".into(),
            message: stderr.trim().to_string(),
        });
    }

    status(paths, config, version)
}

pub fn read_logs(paths: &AppPaths, version: &str, tail_lines: usize) -> Result<String> {
    let log_file = paths.postgres_log_file(version);
    if !log_file.is_file() {
        return Ok(String::new());
    }
    let content = fs::read_to_string(&log_file)?;
    let lines: Vec<&str> = content.lines().collect();
    let start = lines.len().saturating_sub(tail_lines);
    Ok(lines[start..].join("\n"))
}

fn ensure_pg_bin_dir(paths: &AppPaths, version: &str) -> Result<PathBuf> {
    if let Some(found) = crate::discovery::find_installed(paths, ToolId::Postgres, version)
        && found.bin_dir.is_dir()
    {
        return Ok(found.bin_dir);
    }
    Err(Error::VersionNotInstalled {
        tool: "postgres".into(),
        version: version.into(),
    })
}

fn check_pg_ctl_status(
    paths: &AppPaths,
    version: &str,
    data_dir: &PathBuf,
) -> (bool, Option<u32>) {
    let Ok(bin_dir) = ensure_pg_bin_dir(paths, version) else {
        return (false, None);
    };
    let pg_ctl = bin_dir.join("pg_ctl");
    if !pg_ctl.is_file() {
        return (false, None);
    }
    let Ok(output) = Command::new(&pg_ctl)
        .arg("-D")
        .arg(data_dir)
        .arg("status")
        .output()
    else {
        return (false, None);
    };

    if !output.status.success() {
        return (false, None);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let pid = stdout
        .split("PID:")
        .nth(1)
        .and_then(|s| s.split(')').next())
        .and_then(|s| s.trim().parse::<u32>().ok());
    (true, pid)
}

fn pick_next_port(config: &GlobalConfig) -> u16 {
    let used: std::collections::HashSet<u16> = config.postgres.values().map(|c| c.port).collect();
    for port in 5432..5500 {
        if !used.contains(&port) {
            return port;
        }
    }
    5432
}
