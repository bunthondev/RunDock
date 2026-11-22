use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use manage_apps_core::{AppPaths, ToolId, ToolManager, shims};
use std::env;
use std::ffi::OsString;
use std::io::{self, Write};
use std::process::{Command, ExitCode};

#[derive(Parser)]
#[command(
    name = "manage-apps",
    version,
    about = "Self-contained version & service manager for Node.js, pnpm, Python, PHP, and PostgreSQL"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Install a tool version (e.g. `manage-apps install node 22`, `manage-apps install php latest`)
    Install {
        tool: ToolId,
        #[arg(default_value = "latest")]
        version: String,
    },
    /// Uninstall an installed tool version
    Uninstall { tool: ToolId, version: String },
    /// List installed versions for one or all tools
    #[command(alias = "ls")]
    List { tool: Option<ToolId> },
    /// List downloadable remote versions for a tool
    #[command(alias = "ls-remote")]
    ListRemote {
        tool: ToolId,
        /// Bypass local cache and fetch fresh upstream data
        #[arg(long)]
        refresh: bool,
        /// Maximum number of versions to display
        #[arg(long, default_value_t = 25)]
        limit: usize,
    },
    /// Set active version globally or for the current project (--local)
    Use {
        tool: ToolId,
        version: String,
        /// Pin version in `.manage-apps.toml` in the current directory
        #[arg(long, short = 'l')]
        local: bool,
    },
    /// Show currently resolved active versions in the current directory
    Current,
    /// Print the resolved executable path for a shimmed binary
    Which { binary: String },
    /// Install the CLI into ~/.manage-apps/bin, rebuild shims, and optionally update ~/.zshrc
    Setup {
        /// Automatically append PATH configuration to ~/.zshrc
        #[arg(long)]
        shell: bool,
    },
    /// Rebuild all command shims in ~/.manage-apps/shims
    Reshim,
    /// Check environment, PATH, CLI, and shims health
    Doctor,
    /// Show curated tips & tricks cheatsheet for a tool (e.g. `manage-apps tips python`)
    Tips { tool: ToolId },
    /// Inspect listening TCP ports or stop a process by PID
    Ports {
        /// Terminate a listening process by PID
        #[arg(long)]
        kill: Option<u32>,
        /// Use SIGKILL instead of SIGTERM when stopping a PID
        #[arg(long)]
        force: bool,
    },
    /// Export ManageApps setup (defaults, service ports, projects) as JSON
    Export {
        /// Optional file path to write JSON (defaults to stdout)
        #[arg(short, long)]
        output: Option<std::path::PathBuf>,
    },
    /// Import a previously exported ManageApps JSON setup snapshot
    Import {
        /// Path to exported JSON snapshot file
        file: std::path::PathBuf,
    },
    /// Manage local PostgreSQL clusters (init, start, stop, status, logs, port)
    Pg {
        #[command(subcommand)]
        action: PgCommands,
    },
    /// Manage local services (Caddy, Mailpit, Nginx)
    Service {
        #[command(subcommand)]
        action: ServiceCommands,
    },
}

#[derive(Subcommand)]
enum ServiceCommands {
    /// Start a local service (e.g. `manage-apps service start mailpit latest`)
    Start {
        tool: ToolId,
        #[arg(default_value = "latest")]
        version: String,
    },
    /// Stop a local service
    Stop {
        tool: ToolId,
        #[arg(default_value = "latest")]
        version: String,
    },
    /// Check local service status & endpoints
    Status {
        tool: ToolId,
        #[arg(default_value = "latest")]
        version: String,
    },
    /// Configure service port (and optional secondary Web UI port for Mailpit)
    Port {
        tool: ToolId,
        version: String,
        port: u16,
        #[arg(long)]
        ui_port: Option<u16>,
    },
    /// Print recent logs for a local service
    Logs {
        tool: ToolId,
        #[arg(default_value = "latest")]
        version: String,
        #[arg(long, default_value_t = 60)]
        lines: usize,
    },
}

#[derive(Subcommand)]
enum PgCommands {
    /// Initialize a data cluster for an installed PostgreSQL version
    Init {
        version: String,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Start a PostgreSQL cluster
    Start { version: String },
    /// Stop a PostgreSQL cluster
    Stop { version: String },
    /// Check PostgreSQL cluster status & connection URL
    Status { version: String },
    /// Change the port configured for a PostgreSQL version
    Port { version: String, port: u16 },
    /// Print recent PostgreSQL server logs
    Logs {
        version: String,
        #[arg(long, default_value_t = 40)]
        lines: usize,
    },
}

fn main() -> ExitCode {
    // Ultra-fast synchronous shim path: bypass Clap & Tokio entirely (< 2ms overhead)
    let raw_args: Vec<OsString> = env::args_os().collect();
    if raw_args.len() >= 3 && raw_args[1] == "__shim" {
        let bin_name = raw_args[2].to_string_lossy().to_string();
        let pass_args = &raw_args[3..];
        return run_shim_fast(&bin_name, pass_args);
    }

    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            eprintln!("manage-apps: failed to initialize runtime: {err}");
            return ExitCode::FAILURE;
        }
    };

    match rt.block_on(run_cli()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run_shim_fast(bin_name: &str, args: &[OsString]) -> ExitCode {
    let paths = match AppPaths::detect() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("manage-apps: {e}");
            return ExitCode::from(127);
        }
    };
    let cwd = env::current_dir().unwrap_or_else(|_| paths.root().to_path_buf());
    let resolved = match shims::resolve_command_fast(&paths, bin_name, &cwd) {
        Ok(cmd) => cmd,
        Err(e) => {
            eprintln!("manage-apps: {e}");
            return ExitCode::from(127);
        }
    };

    let existing_path = env::var_os("PATH").unwrap_or_default();
    let mut path_entries = resolved.extra_path_dirs;
    path_entries.extend(env::split_paths(&existing_path));
    let new_path = env::join_paths(path_entries).unwrap_or(existing_path);

    let mut cmd = Command::new(&resolved.program);
    cmd.args(&resolved.prefix_args)
        .args(args)
        .env("PATH", new_path);

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = cmd.exec();
        eprintln!(
            "manage-apps: failed to exec '{}': {err}",
            resolved.program.display()
        );
        ExitCode::from(126)
    }

    #[cfg(not(unix))]
    {
        match cmd.status() {
            Ok(status) => ExitCode::from(status.code().unwrap_or(1) as u8),
            Err(err) => {
                eprintln!(
                    "manage-apps: failed to launch '{}': {err}",
                    resolved.program.display()
                );
                ExitCode::from(126)
            }
        }
    }
}

async fn run_cli() -> Result<()> {
    let cli = Cli::parse();
    let manager = ToolManager::new()?;

    match cli.command {
        Commands::Install { tool, version } => {
            println!("Installing {} ({version})...", tool.display_name());
            let installed = manager
                .install(tool, &version, |p| match p.stage.as_str() {
                    "downloading" => {
                        if let Some(pct) = p.percent {
                            eprint!(
                                "\r  Downloading {} {} ... {:5.1}% ({:.1} MB)",
                                tool,
                                p.version,
                                pct,
                                p.downloaded as f64 / 1_048_576.0
                            );
                        } else {
                            eprint!(
                                "\r  Downloading {} {} ... {:.1} MB",
                                tool,
                                p.version,
                                p.downloaded as f64 / 1_048_576.0
                            );
                        }
                        let _ = io::stderr().flush();
                    }
                    "extracting" => {
                        eprintln!("\r  Extracting {} {}...                         ", tool, p.version);
                    }
                    _ => {}
                })
                .await?;
            println!(
                "Installed {} {} -> {}",
                tool.display_name(),
                installed.version,
                installed.path
            );
        }

        Commands::Uninstall { tool, version } => {
            let plan = manager.uninstall_plan(tool, &version)?;
            println!("Uninstalling {} {} ({})...", tool.display_name(), plan.version, plan.source.label());
            println!("  Action: {}", plan.action_description);
            let removed = manager.uninstall(tool, &version)?;
            println!("Uninstalled {} {removed}", tool.display_name());
        }

        Commands::List { tool } => {
            let tools: Vec<ToolId> = match tool {
                Some(t) => vec![t],
                None => ToolId::all().to_vec(),
            };
            for t in tools {
                let installed = manager.list_installed(t)?;
                println!("{}", t.display_name());
                if installed.is_empty() {
                    println!("  (none installed)");
                } else {
                    for item in installed {
                        let marker = if item.is_active { "*" } else { " " };
                        let detail = if item.source.is_managed() {
                            format!("{:.1} MB", item.size_bytes as f64 / 1_048_576.0)
                        } else if let Some(ref formula) = item.formula {
                            format!("{}: {formula}", item.source.label())
                        } else {
                            item.source.label().to_string()
                        };
                        let active_note = if item.is_global_default {
                            " (global)"
                        } else if item.is_active {
                            " (active)"
                        } else {
                            ""
                        };
                        println!("  {marker} {:<12} [{detail}]{active_note}", item.version);
                    }
                }
            }
        }

        Commands::ListRemote {
            tool,
            refresh,
            limit,
        } => {
            let remote = manager.list_remote(tool, refresh).await?;
            let installed: std::collections::HashSet<String> = manager
                .list_installed(tool)?
                .into_iter()
                .map(|v| v.version)
                .collect();

            println!(
                "Available {} versions for {}:",
                tool.display_name(),
                manager.platform()
            );
            for item in remote.into_iter().take(limit) {
                let inst = if installed.contains(&item.version) {
                    "[installed]"
                } else {
                    ""
                };
                let lts = item
                    .lts
                    .as_deref()
                    .map(|l| format!("LTS ({l})"))
                    .unwrap_or_default();
                let date = item.released_at.as_deref().unwrap_or("");
                println!("  {:<12} {:<12} {:<14} {inst}", item.version, date, lts);
            }
        }

        Commands::Use {
            tool,
            version,
            local,
        } => {
            if local {
                let cwd = env::current_dir()?;
                let (ver, file) = manager.set_local(&cwd, tool, &version)?;
                println!(
                    "Pinned {} {ver} locally in {}",
                    tool.display_name(),
                    file.display()
                );
            } else {
                let ver = manager.set_global(tool, &version)?;
                println!("Active global {} set to {ver}", tool.display_name());
            }
        }

        Commands::Current => {
            let cwd = env::current_dir()?;
            println!("Active tools in {}:", cwd.display());
            for &tool in ToolId::all() {
                let st = manager.resolve_active(tool, &cwd)?;
                let ver = st
                    .active_version
                    .as_deref()
                    .or(st.requested_version.as_deref())
                    .unwrap_or("—");
                let note = if st.active_version.is_some() {
                    format!("({})", st.source)
                } else if st.requested_version.is_some() {
                    format!("({} — NOT INSTALLED)", st.source)
                } else {
                    "(not configured)".to_string()
                };
                println!("  {:<12} {:<12} {note}", tool.display_name(), ver);
            }
        }

        Commands::Which { binary } => {
            let cwd = env::current_dir()?;
            let (exe, _) = manager.resolve_binary_for_shim(&binary, &cwd)?;
            println!("{}", exe.display());
        }

        Commands::Setup { shell } => {
            let current_exe = env::current_exe()?;
            let installed_cli = shims::install_cli_binary(manager.paths(), &current_exe)?;
            let created_shims = manager.rebuild_shims()?;
            println!("Installed CLI to {}", installed_cli.display());
            println!("Rebuilt {} shims in {}", created_shims.len(), manager.paths().shims_dir().display());
            if shell {
                let rc = shims::configure_zshrc(manager.paths())?;
                println!("Updated {} — restart your terminal or run: source {}", rc.display(), rc.display());
            } else if !shims::is_shims_on_path(manager.paths()) {
                println!("\nAdd this to your shell profile (~/.zshrc):");
                for snip in shims::shell_init_snippets(manager.paths()) {
                    if snip.shell == "zsh" {
                        println!("  {}", snip.snippet.replace('\n', "\n  "));
                    }
                }
            }
        }

        Commands::Reshim => {
            let shims = manager.rebuild_shims()?;
            println!("Rebuilt {} shims: {}", shims.len(), shims.join(", "));
        }

        Commands::Doctor => {
            let report = manager.doctor()?;
            let path_status = if report.shims_on_path {
                "yes (active in current shell)".to_string()
            } else if report.shell_rc_configured {
                format!(
                    "configured in {} (run `source ~/.zshrc` or open a new terminal)",
                    report.configured_shell_files.join(", ")
                )
            } else {
                "NO (run `manage-apps setup --shell`)".to_string()
            };
            println!("ManageApps Doctor");
            println!("  Platform      : {}", report.platform);
            println!("  Home dir      : {}", report.home_dir);
            println!("  Shims dir     : {}", report.shims_dir);
            println!("  Shims on PATH : {path_status}");
            println!(
                "  CLI installed : {} ({})",
                if report.cli_installed { "yes" } else { "no" },
                report.cli_path
            );
            println!("  Active shims  : {}", report.shim_count);
        }

        Commands::Tips { tool } => {
            let tips = manager.tips(tool)?;
            println!("{} — Tips & Tricks\n", tool.display_name());
            for (idx, tip) in tips.iter().enumerate() {
                println!("{}. [{}] {}", idx + 1, tip.category, tip.title);
                println!("   {}", tip.summary);
                if let Some(ref cmd) = tip.command {
                    for line in cmd.lines() {
                        println!("     $ {line}");
                    }
                }
                if let Some(ref note) = tip.note {
                    println!("   Note: {note}");
                }
                println!();
            }
        }

        Commands::Ports { kill, force } => {
            if let Some(pid) = kill {
                manager.kill_port_process(pid, force)?;
                println!(
                    "Sent {} to PID {pid}",
                    if force { "SIGKILL" } else { "SIGTERM" }
                );
            } else {
                let ports = manager.list_listening_ports()?;
                if ports.is_empty() {
                    println!("No listening TCP ports found.");
                } else {
                    println!(
                        "{:<7} {:<8} {:<16} {:<16} {}",
                        "PORT", "PID", "SERVICE", "PROCESS", "ADDRESS"
                    );
                    for p in ports {
                        let svc = p.known_service.as_deref().unwrap_or("—");
                        println!(
                            "{:<7} {:<8} {:<16} {:<16} {}",
                            p.port, p.pid, svc, p.process, p.address
                        );
                    }
                }
            }
        }

        Commands::Export { output } => {
            let json = manager.export_setup_json()?;
            if let Some(path) = output {
                std::fs::write(&path, &json)?;
                println!("Exported ManageApps setup to {}", path.display());
            } else {
                println!("{json}");
            }
        }

        Commands::Import { file } => {
            let json = std::fs::read_to_string(&file)?;
            let snap = manager.import_setup_json(&json)?;
            println!(
                "Imported setup ({} defaults, {} projects, {} Postgres configs, {} service configs)",
                snap.defaults.len(),
                snap.projects.len(),
                snap.postgres.len(),
                snap.services.len()
            );
        }

        Commands::Service { action } => match action {
            ServiceCommands::Start { tool, version } => {
                let st = manager.service_start(tool, &version)?;
                println!(
                    "Started {} {} (PID {:?}) -> {}",
                    tool.display_name(),
                    st.version,
                    st.pid,
                    st.url
                );
                if let Some(sec) = st.secondary_url {
                    println!("  Secondary endpoint: {sec}");
                }
            }
            ServiceCommands::Stop { tool, version } => {
                let st = manager.service_stop(tool, &version)?;
                println!("Stopped {} {}", tool.display_name(), st.version);
            }
            ServiceCommands::Status { tool, version } => {
                let st = manager.service_status(tool, &version)?;
                println!("{} {}", tool.display_name(), st.version);
                println!("  Running  : {} (PID: {:?})", st.running, st.pid);
                println!("  Port     : {}", st.port);
                if let Some(sp) = st.secondary_port {
                    println!("  UI Port  : {sp}");
                }
                println!("  URL      : {}", st.url);
                if let Some(sec) = st.secondary_url {
                    println!("  Endpoint : {sec}");
                }
                println!("  Log file : {}", st.log_file);
            }
            ServiceCommands::Port {
                tool,
                version,
                port,
                ui_port,
            } => {
                let st = manager.service_set_ports(tool, &version, port, ui_port)?;
                println!(
                    "Configured {} {} port -> {} (UI: {:?})",
                    tool.display_name(),
                    st.version,
                    st.port,
                    st.secondary_port
                );
            }
            ServiceCommands::Logs {
                tool,
                version,
                lines,
            } => {
                let logs = manager.service_logs(tool, &version, lines)?;
                if logs.is_empty() {
                    bail!("No log entries found for {} {version}", tool.display_name());
                }
                println!("{logs}");
            }
        },

        Commands::Pg { action } => match action {
            PgCommands::Init { version, port } => {
                let st = manager.postgres_init(&version, port)?;
                println!(
                    "Initialized PostgreSQL {} cluster at {} (port {})",
                    st.version, st.data_dir, st.port
                );
            }
            PgCommands::Start { version } => {
                let st = manager.postgres_start(&version)?;
                println!(
                    "Started PostgreSQL {} (PID {:?}) -> {}",
                    st.version, st.pid, st.connection_url
                );
            }
            PgCommands::Stop { version } => {
                let st = manager.postgres_stop(&version)?;
                println!("Stopped PostgreSQL {}", st.version);
            }
            PgCommands::Status { version } => {
                let st = manager.postgres_status(&version)?;
                println!("PostgreSQL {}", st.version);
                println!("  Initialized : {}", st.initialized);
                println!("  Running     : {} (PID: {:?})", st.running, st.pid);
                println!("  Port        : {}", st.port);
                println!("  URL         : {}", st.connection_url);
                println!("  Data dir    : {}", st.data_dir);
            }
            PgCommands::Port { version, port } => {
                let st = manager.postgres_set_port(&version, port)?;
                if st.running {
                    println!(
                        "Updated configured port for PostgreSQL {} to {} (restart cluster to apply).",
                        st.version, st.port
                    );
                } else {
                    println!(
                        "Configured port for PostgreSQL {} -> {}",
                        st.version, st.port
                    );
                }
            }
            PgCommands::Logs { version, lines } => {
                let logs = manager.postgres_logs(&version, lines)?;
                if logs.is_empty() {
                    bail!("No log entries found for PostgreSQL {version}");
                }
                println!("{logs}");
            }
        },
    }

    Ok(())
}
