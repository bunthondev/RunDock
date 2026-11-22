use crate::config::GlobalConfig;
use crate::discovery;
use crate::error::{Error, Result};
use crate::paths::AppPaths;
use crate::providers::ToolId;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceConfig {
    pub port: u16,
    #[serde(default)]
    pub secondary_port: Option<u16>,
    #[serde(default)]
    pub document_root: Option<String>,
}

impl ServiceConfig {
    pub fn default_for(tool: ToolId) -> Self {
        match tool {
            ToolId::Caddy => Self {
                port: 8080,
                secondary_port: None,
                document_root: None,
            },
            ToolId::Mailpit => Self {
                port: 1025,               // SMTP port
                secondary_port: Some(8025), // Web UI port
                document_root: None,
            },
            ToolId::Nginx => Self {
                port: 8081,
                secondary_port: None,
                document_root: None,
            },
            _ => Self {
                port: 8000,
                secondary_port: None,
                document_root: None,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalServiceStatus {
    pub tool: ToolId,
    pub version: String,
    pub running: bool,
    pub pid: Option<u32>,
    pub port: u16,
    pub secondary_port: Option<u16>,
    pub url: String,
    pub secondary_url: Option<String>,
    pub data_dir: String,
    pub log_file: String,
}

fn config_key(tool: ToolId, version: &str) -> String {
    format!("{}:{version}", tool.as_str())
}

pub fn get_service_config(config: &GlobalConfig, tool: ToolId, version: &str) -> ServiceConfig {
    config
        .services
        .get(&config_key(tool, version))
        .cloned()
        .unwrap_or_else(|| ServiceConfig::default_for(tool))
}

pub fn set_service_ports(
    paths: &AppPaths,
    config: &mut GlobalConfig,
    tool: ToolId,
    version: &str,
    port: u16,
    secondary_port: Option<u16>,
) -> Result<ServiceConfig> {
    let key = config_key(tool, version);
    let entry = config
        .services
        .entry(key)
        .or_insert_with(|| ServiceConfig::default_for(tool));
    entry.port = port;
    if secondary_port.is_some() {
        entry.secondary_port = secondary_port;
    }
    let cloned = entry.clone();
    config.save(paths)?;
    Ok(cloned)
}

fn service_data_dir(paths: &AppPaths, tool: ToolId, version: &str) -> PathBuf {
    paths.data_dir().join(tool.as_str()).join(version)
}

fn service_pid_file(paths: &AppPaths, tool: ToolId, version: &str) -> PathBuf {
    service_data_dir(paths, tool, version).join(format!("{}.pid", tool.as_str()))
}

fn service_log_file(paths: &AppPaths, tool: ToolId, version: &str) -> PathBuf {
    paths
        .logs_dir()
        .join(format!("{}-{version}.log", tool.as_str()))
}

pub fn status(
    paths: &AppPaths,
    config: &GlobalConfig,
    tool: ToolId,
    version: &str,
) -> Result<LocalServiceStatus> {
    let cfg = get_service_config(config, tool, version);
    let data_dir = service_data_dir(paths, tool, version);
    let log_file = service_log_file(paths, tool, version);
    let pid_file = service_pid_file(paths, tool, version);

    let pid = read_live_pid(&pid_file);
    let running = pid.is_some();

    let (url, secondary_url) = match tool {
        ToolId::Mailpit => {
            let ui_port = cfg.secondary_port.unwrap_or(8025);
            (
                format!("http://127.0.0.1:{ui_port}"),
                Some(format!("smtp://127.0.0.1:{}", cfg.port)),
            )
        }
        ToolId::Caddy | ToolId::Nginx => (format!("http://127.0.0.1:{}", cfg.port), None),
        _ => (format!("127.0.0.1:{}", cfg.port), None),
    };

    Ok(LocalServiceStatus {
        tool,
        version: version.to_string(),
        running,
        pid,
        port: cfg.port,
        secondary_port: cfg.secondary_port,
        url,
        secondary_url,
        data_dir: data_dir.to_string_lossy().to_string(),
        log_file: log_file.to_string_lossy().to_string(),
    })
}

pub fn start(
    paths: &AppPaths,
    config: &GlobalConfig,
    tool: ToolId,
    version: &str,
) -> Result<LocalServiceStatus> {
    paths.ensure_layout()?;
    let current = status(paths, config, tool, version)?;
    if current.running {
        return Ok(current);
    }

    let found = discovery::find_installed(paths, tool, version).ok_or_else(|| {
        Error::VersionNotInstalled {
            tool: tool.to_string(),
            version: version.to_string(),
        }
    })?;
    let bin_name = tool.primary_binaries()[0];
    let exe = found.bin_dir.join(bin_name);
    if !exe.is_file() {
        return Err(Error::Other(format!(
            "{bin_name} executable not found at {}",
            exe.display()
        )));
    }

    let cfg = get_service_config(config, tool, &found.version);
    let data_dir = service_data_dir(paths, tool, &found.version);
    let log_file = service_log_file(paths, tool, &found.version);
    let pid_file = service_pid_file(paths, tool, &found.version);
    fs::create_dir_all(&data_dir)?;

    let log_out = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_file)?;
    let log_err = log_out.try_clone()?;

    let mut cmd = Command::new(&exe);
    match tool {
        ToolId::Caddy => {
            let www = ensure_starter_site(&data_dir, &cfg, "Caddy", &found.version)?;
            let caddyfile = data_dir.join("Caddyfile");
            let conf = format!(
                ":{} {{\n    root * \"{}\"\n    file_server\n}}\n",
                cfg.port,
                www.display()
            );
            fs::write(&caddyfile, conf)?;
            cmd.arg("run").arg("--config").arg(&caddyfile);
        }
        ToolId::Mailpit => {
            let ui_port = cfg.secondary_port.unwrap_or(8025);
            let db_file = data_dir.join("mailpit.db");
            cmd.arg("--smtp")
                .arg(format!("127.0.0.1:{}", cfg.port))
                .arg("--listen")
                .arg(format!("127.0.0.1:{ui_port}"))
                .arg("--database")
                .arg(&db_file);
        }
        ToolId::Nginx => {
            let www = ensure_starter_site(&data_dir, &cfg, "Nginx", &found.version)?;
            let temp_dir = data_dir.join("temp");
            fs::create_dir_all(&temp_dir)?;
            let nginx_conf = data_dir.join("nginx.conf");
            let conf = format!(
                r#"worker_processes 1;
pid "{pid}";
error_log "{err}" info;

events {{
    worker_connections 1024;
}}

http {{
    default_type application/octet-stream;
    access_log "{acc}";
    client_body_temp_path "{tmp}/client_body";
    proxy_temp_path "{tmp}/proxy";
    fastcgi_temp_path "{tmp}/fastcgi";
    uwsgi_temp_path "{tmp}/uwsgi";
    scgi_temp_path "{tmp}/scgi";

    server {{
        listen 127.0.0.1:{port};
        server_name localhost;
        root "{root}";
        index index.html;

        location / {{
            try_files $uri $uri/ =404;
        }}
    }}
}}
"#,
                pid = data_dir.join("nginx-internal.pid").display(),
                err = log_file.display(),
                acc = data_dir.join("access.log").display(),
                tmp = temp_dir.display(),
                port = cfg.port,
                root = www.display(),
            );
            fs::write(&nginx_conf, conf)?;
            cmd.arg("-p")
                .arg(&data_dir)
                .arg("-c")
                .arg(&nginx_conf)
                .arg("-g")
                .arg("daemon off;");
        }
        _ => {
            return Err(Error::Other(format!(
                "{} is not managed by the generic local service runner",
                tool.display_name()
            )));
        }
    }

    let child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_out))
        .stderr(Stdio::from(log_err))
        .spawn()
        .map_err(|e| Error::CommandFailed {
            cmd: exe.to_string_lossy().to_string(),
            message: e.to_string(),
        })?;

    fs::write(&pid_file, child.id().to_string())?;
    // Give the process a brief moment to bind or fail fast
    std::thread::sleep(std::time::Duration::from_millis(220));
    let st = status(paths, config, tool, &found.version)?;
    if !st.running {
        let recent = read_logs(paths, tool, &found.version, 15).unwrap_or_default();
        return Err(Error::CommandFailed {
            cmd: format!("{} start", tool.as_str()),
            message: if recent.is_empty() {
                format!(
                    "{} exited immediately (check if port {} is already in use)",
                    tool.display_name(),
                    cfg.port
                )
            } else {
                recent
            },
        });
    }
    Ok(st)
}

pub fn stop(
    paths: &AppPaths,
    config: &GlobalConfig,
    tool: ToolId,
    version: &str,
) -> Result<LocalServiceStatus> {
    let pid_file = service_pid_file(paths, tool, version);
    if let Some(pid) = read_live_pid(&pid_file) {
        let _ = terminate_pid(pid);
        for _ in 0..15 {
            if !is_pid_alive(pid) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    let _ = fs::remove_file(&pid_file);
    status(paths, config, tool, version)
}

pub fn read_logs(
    paths: &AppPaths,
    tool: ToolId,
    version: &str,
    tail_lines: usize,
) -> Result<String> {
    let log_file = service_log_file(paths, tool, version);
    if !log_file.is_file() {
        return Ok(String::new());
    }
    let content = fs::read_to_string(&log_file)?;
    let lines: Vec<&str> = content.lines().collect();
    let start = lines.len().saturating_sub(tail_lines);
    Ok(lines[start..].join("\n"))
}

fn ensure_starter_site(
    data_dir: &Path,
    cfg: &ServiceConfig,
    name: &str,
    version: &str,
) -> Result<PathBuf> {
    let www = cfg
        .document_root
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| data_dir.join("www"));
    fs::create_dir_all(&www)?;
    let index = www.join("index.html");
    if !index.exists() {
        let html = format!(
            "<!doctype html><html><body style='font-family:system-ui;padding:40px'><h1>{name} {version}</h1><p>Running via ManageApps on port {}.</p></body></html>\n",
            cfg.port
        );
        let _ = fs::write(&index, html);
    }
    Ok(www)
}

fn read_live_pid(pid_file: &Path) -> Option<u32> {
    let raw = fs::read_to_string(pid_file).ok()?;
    let pid = raw.trim().parse::<u32>().ok()?;
    if is_pid_alive(pid) {
        Some(pid)
    } else {
        let _ = fs::remove_file(pid_file);
        None
    }
}

#[cfg(unix)]
fn is_pid_alive(pid: u32) -> bool {
    Command::new("kill")
        .arg("-0")
        .arg(pid.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_pid_alive(_pid: u32) -> bool {
    false
}

#[cfg(unix)]
fn terminate_pid(pid: u32) -> Result<()> {
    let _ = Command::new("kill")
        .arg("-TERM")
        .arg(pid.to_string())
        .status()?;
    Ok(())
}

#[cfg(not(unix))]
fn terminate_pid(_pid: u32) -> Result<()> {
    Ok(())
}
