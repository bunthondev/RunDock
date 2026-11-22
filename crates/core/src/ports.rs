use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ListeningPort {
    pub port: u16,
    pub pid: u32,
    pub process: String,
    pub user: String,
    pub address: String,
    pub command: String,
    pub known_service: Option<String>,
}

/// Lists active TCP listening ports on macOS/Unix using `lsof` + `ps`.
#[cfg(unix)]
pub fn list_listening_ports() -> Result<Vec<ListeningPort>> {
    let output = Command::new("lsof")
        .args(["-iTCP", "-sTCP:LISTEN", "-n", "-P", "-F", "pcnLu"])
        .output()?;

    // lsof exits 1 when there are 0 matching sockets
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut entries = parse_lsof_field_output(&stdout);

    // Enrich with full command lines from `ps`
    let pids: Vec<String> = entries
        .iter()
        .map(|e| e.pid.to_string())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();

    if !pids.is_empty()
        && let Ok(ps_out) = Command::new("ps")
            .args(["-p", &pids.join(","), "-o", "pid=,args="])
            .output()
    {
        let mut cmd_map: HashMap<u32, String> = HashMap::new();
        for line in String::from_utf8_lossy(&ps_out.stdout).lines() {
            let trimmed = line.trim();
            if let Some((pid_str, args)) = trimmed.split_once(char::is_whitespace)
                && let Ok(pid) = pid_str.trim().parse::<u32>()
            {
                cmd_map.insert(pid, args.trim().to_string());
            }
        }
        for entry in &mut entries {
            if let Some(cmd) = cmd_map.get(&entry.pid) {
                entry.command = cmd.clone();
                if entry.known_service.is_none() {
                    entry.known_service = detect_known_service(&entry.process, cmd);
                }
            }
        }
    }

    entries.sort_by_key(|e| (e.port, e.pid));
    Ok(entries)
}

#[cfg(not(unix))]
pub fn list_listening_ports() -> Result<Vec<ListeningPort>> {
    Ok(Vec::new())
}

pub fn kill_process(pid: u32, force: bool) -> Result<()> {
    if pid <= 1 {
        return Err(Error::Other("refusing to terminate system PID <= 1".into()));
    }
    #[cfg(unix)]
    {
        let sig = if force { "-KILL" } else { "-TERM" };
        let output = Command::new("kill")
            .arg(sig)
            .arg(pid.to_string())
            .output()?;
        if !output.status.success() {
            return Err(Error::CommandFailed {
                cmd: format!("kill {sig} {pid}"),
                message: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = force;
        Err(Error::UnsupportedPlatform("kill_process".into()))
    }
}

fn parse_lsof_field_output(raw: &str) -> Vec<ListeningPort> {
    let mut current_pid: Option<u32> = None;
    let mut current_proc = String::new();
    let mut current_user = String::new();
    let mut dedup: BTreeMap<(u16, u32), ListeningPort> = BTreeMap::new();

    for line in raw.lines() {
        let mut chars = line.chars();
        let Some(tag) = chars.next() else {
            continue;
        };
        let val = chars.as_str();
        match tag {
            'p' => {
                current_pid = val.parse::<u32>().ok();
                current_proc.clear();
                current_user.clear();
            }
            'c' => current_proc = val.to_string(),
            'L' => current_user = val.to_string(),
            'n' => {
                if let Some(pid) = current_pid
                    && let Some((addr, port)) = parse_lsof_endpoint(val)
                {
                    let key = (port, pid);
                    dedup.entry(key).or_insert_with(|| ListeningPort {
                        port,
                        pid,
                        known_service: detect_known_service(&current_proc, ""),
                        process: current_proc.clone(),
                        user: current_user.clone(),
                        address: addr,
                        command: current_proc.clone(),
                    });
                }
            }
            _ => {}
        }
    }

    dedup.into_values().collect()
}

fn parse_lsof_endpoint(endpoint: &str) -> Option<(String, u16)> {
    // Handles `127.0.0.1:5432`, `*:3000`, `[::1]:8080`, `[::]:5432`
    let (addr, port_str) = endpoint.rsplit_once(':')?;
    let port = port_str.parse::<u16>().ok()?;
    Some((addr.to_string(), port))
}

fn detect_known_service(process: &str, command: &str) -> Option<String> {
    let p = process.to_ascii_lowercase();
    let c = command.to_ascii_lowercase();

    if p.contains("postgres") || c.contains("postgres") {
        return Some("PostgreSQL".into());
    }
    if p == "caddy" || c.contains("/caddy") {
        return Some("Caddy".into());
    }
    if p == "mailpit" || c.contains("mailpit") {
        return Some("Mailpit".into());
    }
    if p == "nginx" || c.contains("nginx") {
        return Some("Nginx".into());
    }
    if p == "node" || p.starts_with("node") {
        return Some("Node.js".into());
    }
    if p == "bun" {
        return Some("Bun".into());
    }
    if p == "deno" {
        return Some("Deno".into());
    }
    if p.starts_with("php") {
        return Some("PHP".into());
    }
    if p.starts_with("python") {
        return Some("Python".into());
    }
    if p == "java" {
        return Some("Java".into());
    }
    if p.contains("redis") || p.contains("valkey") {
        return Some("Redis / Valkey".into());
    }
    if p.contains("mysqld") || p.contains("mariadbd") {
        return Some("MySQL / MariaDB".into());
    }
    if p.contains("mongod") {
        return Some("MongoDB".into());
    }
    if c.contains("vite") {
        return Some("Vite Dev".into());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_lsof_field_output() {
        let sample = "p1234\ncpostgres\nLpuchan\nn127.0.0.1:5432\nn[::1]:5432\np5678\ncnode\nLpuchan\nn*:3000\n";
        let ports = parse_lsof_field_output(sample);
        assert_eq!(ports.len(), 2);
        assert_eq!(ports[0].port, 3000);
        assert_eq!(ports[0].known_service.as_deref(), Some("Node.js"));
        assert_eq!(ports[1].port, 5432);
        assert_eq!(ports[1].known_service.as_deref(), Some("PostgreSQL"));
    }
}
