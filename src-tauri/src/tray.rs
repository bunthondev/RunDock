use crate::AppState;
use rundock_core::{ToolId, ToolManager, ToolOverview};
use serde::Serialize;
use std::str::FromStr;
use std::sync::Arc;
use tauri::image::Image;
use tauri::menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, Wry};

pub const TRAY_ID: &str = "rundock-tray";

#[derive(Debug, Clone, Serialize)]
pub struct TrayNotification {
    pub message: Option<String>,
    pub level: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    OpenApp,
    OpenPorts,
    OpenTool(ToolId),
    SwitchVersion { tool: ToolId, version: String },
    PostgresStart(String),
    PostgresStop(String),
    PostgresStartAll,
    PostgresStopAll,
    ServiceStart { tool: ToolId, version: String },
    ServiceStop { tool: ToolId, version: String },
    Refresh,
    RebuildShims,
    CheckUpdates,
    Quit,
}

impl TrayAction {
    pub fn to_menu_id(&self) -> String {
        match self {
            TrayAction::OpenApp => "tray:open".into(),
            TrayAction::OpenPorts => "tray:ports".into(),
            TrayAction::OpenTool(tool) => format!("tray:open_tool:{}", tool.as_str()),
            TrayAction::SwitchVersion { tool, version } => {
                format!("tray:use:{}:{version}", tool.as_str())
            }
            TrayAction::PostgresStart(ver) => format!("tray:pg_start:{ver}"),
            TrayAction::PostgresStop(ver) => format!("tray:pg_stop:{ver}"),
            TrayAction::PostgresStartAll => "tray:pg_start_all".into(),
            TrayAction::PostgresStopAll => "tray:pg_stop_all".into(),
            TrayAction::ServiceStart { tool, version } => {
                format!("tray:svc_start:{}:{version}", tool.as_str())
            }
            TrayAction::ServiceStop { tool, version } => {
                format!("tray:svc_stop:{}:{version}", tool.as_str())
            }
            TrayAction::Refresh => "tray:refresh".into(),
            TrayAction::RebuildShims => "tray:reshim".into(),
            TrayAction::CheckUpdates => "tray:check_updates".into(),
            TrayAction::Quit => "tray:quit".into(),
        }
    }

    pub fn from_menu_id(id: &str) -> Option<Self> {
        match id {
            "tray:open" => Some(TrayAction::OpenApp),
            "tray:ports" => Some(TrayAction::OpenPorts),
            "tray:pg_start_all" => Some(TrayAction::PostgresStartAll),
            "tray:pg_stop_all" => Some(TrayAction::PostgresStopAll),
            "tray:refresh" => Some(TrayAction::Refresh),
            "tray:reshim" => Some(TrayAction::RebuildShims),
            "tray:check_updates" => Some(TrayAction::CheckUpdates),
            "tray:quit" => Some(TrayAction::Quit),
            _ => {
                if let Some(rest) = id.strip_prefix("tray:open_tool:") {
                    return ToolId::from_str(rest).ok().map(TrayAction::OpenTool);
                }
                if let Some(rest) = id.strip_prefix("tray:use:") {
                    let (tool_str, version) = rest.split_once(':')?;
                    let tool = ToolId::from_str(tool_str).ok()?;
                    return Some(TrayAction::SwitchVersion {
                        tool,
                        version: version.to_string(),
                    });
                }
                if let Some(ver) = id.strip_prefix("tray:pg_start:") {
                    return Some(TrayAction::PostgresStart(ver.to_string()));
                }
                if let Some(ver) = id.strip_prefix("tray:pg_stop:") {
                    return Some(TrayAction::PostgresStop(ver.to_string()));
                }
                if let Some(rest) = id.strip_prefix("tray:svc_start:") {
                    let (tool_str, version) = rest.split_once(':')?;
                    let tool = ToolId::from_str(tool_str).ok()?;
                    return Some(TrayAction::ServiceStart {
                        tool,
                        version: version.to_string(),
                    });
                }
                if let Some(rest) = id.strip_prefix("tray:svc_stop:") {
                    let (tool_str, version) = rest.split_once(':')?;
                    let tool = ToolId::from_str(tool_str).ok()?;
                    return Some(TrayAction::ServiceStop {
                        tool,
                        version: version.to_string(),
                    });
                }
                None
            }
        }
    }
}

pub fn init_tray(app: &AppHandle<Wry>, manager: Arc<ToolManager>) -> tauri::Result<()> {
    let (menu, tooltip) = build_tray_menu(app, &manager)?;
    let icon = Image::from_bytes(include_bytes!("../icons/tray-template.png"))?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .icon_as_template(cfg!(target_os = "macos"))
        .tooltip(&tooltip)
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| {
            let Some(action) = TrayAction::from_menu_id(event.id().as_ref()) else {
                return;
            };
            handle_tray_action(app, action);
        })
        .build(app)?;

    Ok(())
}

pub fn refresh_tray(app: &AppHandle<Wry>) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let state = app.state::<AppState>();
    if let Ok((menu, tooltip)) = build_tray_menu(app, &state.manager) {
        let _ = tray.set_menu(Some(menu));
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

pub fn show_main_window(app: &AppHandle<Wry>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn add_tool_submenu<'a>(
    app: &'a AppHandle<Wry>,
    mut menu_builder: MenuBuilder<'a, Wry, AppHandle<Wry>>,
    ov: &ToolOverview,
) -> tauri::Result<MenuBuilder<'a, Wry, AppHandle<Wry>>> {
    let tool = ov.metadata.id;
    let label = match &ov.active_version {
        Some(ver) => format!("{}  ({ver})", ov.metadata.name),
        None if !ov.installed.is_empty() => {
            format!("{}  ({} installed)", ov.metadata.name, ov.installed.len())
        }
        None => format!("{}  (none)", ov.metadata.name),
    };

    let mut sub_builder = SubmenuBuilder::new(app, label);
    if ov.installed.is_empty() {
        let none_item = MenuItemBuilder::new("No versions installed")
            .enabled(false)
            .build(app)?;
        sub_builder = sub_builder.item(&none_item);
    } else {
        for inst in &ov.installed {
            let item_id = TrayAction::SwitchVersion {
                tool,
                version: inst.version.clone(),
            }
            .to_menu_id();
            let item_label = if inst.source.is_managed() {
                inst.version.clone()
            } else {
                format!("{}  [{}]", inst.version, inst.source.label())
            };
            let chk = CheckMenuItemBuilder::with_id(item_id, item_label)
                .checked(inst.is_active)
                .build(app)?;
            sub_builder = sub_builder.item(&chk);
        }
    }

    let manage_label = if ov.installed.is_empty() {
        format!("Install {}...", ov.metadata.name)
    } else {
        format!("Manage {}...", ov.metadata.name)
    };
    let manage_item = MenuItemBuilder::with_id(
        TrayAction::OpenTool(tool).to_menu_id(),
        manage_label,
    )
    .build(app)?;
    let submenu = sub_builder.separator().item(&manage_item).build()?;
    menu_builder = menu_builder.item(&submenu);
    Ok(menu_builder)
}

fn build_tray_menu(
    app: &AppHandle<Wry>,
    manager: &ToolManager,
) -> tauri::Result<(Menu<Wry>, String)> {
    let overviews = manager.overview().unwrap_or_default();

    let mut menu_builder = MenuBuilder::new(app);

    let open_item = MenuItemBuilder::with_id(TrayAction::OpenApp.to_menu_id(), "Open RunDock")
        .build(app)?;
    let ports_item =
        MenuItemBuilder::with_id(TrayAction::OpenPorts.to_menu_id(), "Port & Process Monitor...")
            .build(app)?;
    menu_builder = menu_builder
        .item(&open_item)
        .item(&ports_item)
        .separator();

    let active_count = overviews.iter().filter(|o| o.active_version.is_some()).count();

    // Section 1: Runtimes
    let runtimes_header = MenuItemBuilder::new("Runtimes").enabled(false).build(app)?;
    menu_builder = menu_builder.item(&runtimes_header);
    for ov in overviews.iter().filter(|o| o.metadata.category == "runtime") {
        menu_builder = add_tool_submenu(app, menu_builder, ov)?;
    }

    // Section 2: Package Managers
    menu_builder = menu_builder.separator();
    let pkg_header = MenuItemBuilder::new("Package Managers")
        .enabled(false)
        .build(app)?;
    menu_builder = menu_builder.item(&pkg_header);
    for ov in overviews
        .iter()
        .filter(|o| o.metadata.category == "package-manager")
    {
        menu_builder = add_tool_submenu(app, menu_builder, ov)?;
    }

    // Section 3: Local Services (PostgreSQL + Caddy + Mailpit + Nginx)
    menu_builder = menu_builder.separator();
    let svc_header = MenuItemBuilder::new("Local Services")
        .enabled(false)
        .build(app)?;
    menu_builder = menu_builder.item(&svc_header);

    let mut running_services = 0usize;
    let mut pg_services = Vec::new();
    let mut generic_services = Vec::new();

    for ov in overviews.iter().filter(|o| o.metadata.category == "service") {
        pg_services.extend(ov.postgres_services.clone());
        generic_services.extend(ov.local_services.clone());
    }

    for svc in &pg_services {
        if svc.running {
            running_services += 1;
        }
        let (id, text) = if svc.running {
            (
                TrayAction::PostgresStop(svc.version.clone()).to_menu_id(),
                format!("● PostgreSQL {}  (:{}) — Stop", svc.version, svc.port),
            )
        } else {
            (
                TrayAction::PostgresStart(svc.version.clone()).to_menu_id(),
                format!("○ PostgreSQL {}  (:{}) — Start", svc.version, svc.port),
            )
        };
        let item = MenuItemBuilder::with_id(id, text).build(app)?;
        menu_builder = menu_builder.item(&item);
    }

    for svc in &generic_services {
        if svc.running {
            running_services += 1;
        }
        let port_display = match svc.secondary_port {
            Some(ui) => format!(":{}/UI :{ui}", svc.port),
            None => format!(":{}", svc.port),
        };
        let (id, text) = if svc.running {
            (
                TrayAction::ServiceStop {
                    tool: svc.tool,
                    version: svc.version.clone(),
                }
                .to_menu_id(),
                format!(
                    "● {} {}  ({port_display}) — Stop",
                    svc.tool.display_name(),
                    svc.version
                ),
            )
        } else {
            (
                TrayAction::ServiceStart {
                    tool: svc.tool,
                    version: svc.version.clone(),
                }
                .to_menu_id(),
                format!(
                    "○ {} {}  ({port_display}) — Start",
                    svc.tool.display_name(),
                    svc.version
                ),
            )
        };
        let item = MenuItemBuilder::with_id(id, text).build(app)?;
        menu_builder = menu_builder.item(&item);
    }

    if pg_services.is_empty() && generic_services.is_empty() {
        let install_pg = MenuItemBuilder::with_id(
            TrayAction::OpenTool(ToolId::Postgres).to_menu_id(),
            "Install PostgreSQL / Caddy / Mailpit...",
        )
        .build(app)?;
        menu_builder = menu_builder.item(&install_pg);
    }

    // Section 4: Utilities & Quit
    let refresh_item =
        MenuItemBuilder::with_id(TrayAction::Refresh.to_menu_id(), "Refresh Status").build(app)?;
    let reshim_item =
        MenuItemBuilder::with_id(TrayAction::RebuildShims.to_menu_id(), "Rebuild Shims")
            .build(app)?;
    let updates_item =
        MenuItemBuilder::with_id(TrayAction::CheckUpdates.to_menu_id(), "Check for Updates…")
            .build(app)?;
    let quit_item =
        MenuItemBuilder::with_id(TrayAction::Quit.to_menu_id(), "Quit RunDock").build(app)?;

    let menu = menu_builder
        .separator()
        .item(&refresh_item)
        .item(&reshim_item)
        .item(&updates_item)
        .separator()
        .item(&quit_item)
        .build()?;

    let tooltip = if running_services > 0 {
        format!("RunDock — {running_services} service(s) running, {active_count} active")
    } else if active_count > 0 {
        format!("RunDock — {active_count} tools active")
    } else {
        "RunDock".to_string()
    };

    Ok((menu, tooltip))
}

fn handle_tray_action(app: &AppHandle<Wry>, action: TrayAction) {
    match action {
        TrayAction::OpenApp => {
            show_main_window(app);
            refresh_tray(app);
        }
        TrayAction::OpenPorts => {
            show_main_window(app);
            let _ = app.emit("navigate-route", "ports");
        }
        TrayAction::OpenTool(tool) => {
            show_main_window(app);
            let _ = app.emit("navigate-tool", tool);
        }
        TrayAction::CheckUpdates => {
            crate::updater::check_interactively(app.clone());
        }
        TrayAction::Quit => {
            app.exit(0);
        }
        other => {
            let app_handle = app.clone();
            let manager = app.state::<AppState>().manager.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let notification = execute_background_action(&manager, other);
                refresh_tray(&app_handle);
                let _ = app_handle.emit("state-changed", notification);
            });
        }
    }
}

fn execute_background_action(manager: &ToolManager, action: TrayAction) -> TrayNotification {
    match action {
        TrayAction::SwitchVersion { tool, version } => match manager.set_global(tool, &version) {
            Ok(ver) => TrayNotification {
                message: Some(format!("Global {} switched to {ver}", tool.display_name())),
                level: "success".into(),
            },
            Err(e) => TrayNotification {
                message: Some(format!("Failed to switch {}: {e}", tool.display_name())),
                level: "error".into(),
            },
        },
        TrayAction::PostgresStart(ver) => match manager.postgres_start(&ver) {
            Ok(st) => TrayNotification {
                message: Some(format!(
                    "PostgreSQL {} started on port {}",
                    st.version, st.port
                )),
                level: "success".into(),
            },
            Err(e) => TrayNotification {
                message: Some(format!("Failed to start PostgreSQL {ver}: {e}")),
                level: "error".into(),
            },
        },
        TrayAction::PostgresStop(ver) => match manager.postgres_stop(&ver) {
            Ok(st) => TrayNotification {
                message: Some(format!("Stopped PostgreSQL {}", st.version)),
                level: "success".into(),
            },
            Err(e) => TrayNotification {
                message: Some(format!("Failed to stop PostgreSQL {ver}: {e}")),
                level: "error".into(),
            },
        },
        TrayAction::PostgresStartAll => {
            let installed = manager.list_installed(ToolId::Postgres).unwrap_or_default();
            let mut started = 0usize;
            for v in installed {
                if manager.postgres_start(&v.version).is_ok() {
                    started += 1;
                }
            }
            TrayNotification {
                message: Some(format!("Started {started} PostgreSQL cluster(s)")),
                level: "success".into(),
            }
        }
        TrayAction::PostgresStopAll => {
            let installed = manager.list_installed(ToolId::Postgres).unwrap_or_default();
            let mut stopped = 0usize;
            for v in installed {
                if manager.postgres_stop(&v.version).is_ok() {
                    stopped += 1;
                }
            }
            TrayNotification {
                message: Some(format!("Stopped {stopped} PostgreSQL cluster(s)")),
                level: "success".into(),
            }
        }
        TrayAction::ServiceStart { tool, version } => match manager.service_start(tool, &version) {
            Ok(st) => TrayNotification {
                message: Some(format!(
                    "{} {} started ({})",
                    tool.display_name(),
                    st.version,
                    st.url
                )),
                level: "success".into(),
            },
            Err(e) => TrayNotification {
                message: Some(format!(
                    "Failed to start {} {version}: {e}",
                    tool.display_name()
                )),
                level: "error".into(),
            },
        },
        TrayAction::ServiceStop { tool, version } => match manager.service_stop(tool, &version) {
            Ok(st) => TrayNotification {
                message: Some(format!("Stopped {} {}", tool.display_name(), st.version)),
                level: "success".into(),
            },
            Err(e) => TrayNotification {
                message: Some(format!(
                    "Failed to stop {} {version}: {e}",
                    tool.display_name()
                )),
                level: "error".into(),
            },
        },
        TrayAction::RebuildShims => match manager.rebuild_shims() {
            Ok(shims) => TrayNotification {
                message: Some(format!("Rebuilt {} shims", shims.len())),
                level: "success".into(),
            },
            Err(e) => TrayNotification {
                message: Some(format!("Failed to rebuild shims: {e}")),
                level: "error".into(),
            },
        },
        TrayAction::Refresh
        | TrayAction::OpenApp
        | TrayAction::OpenPorts
        | TrayAction::OpenTool(_)
        | TrayAction::CheckUpdates
        | TrayAction::Quit => TrayNotification {
            message: None,
            level: "success".into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tray_action_id_roundtrip() {
        let cases = vec![
            TrayAction::OpenApp,
            TrayAction::OpenPorts,
            TrayAction::OpenTool(ToolId::Php),
            TrayAction::SwitchVersion {
                tool: ToolId::Go,
                version: "1.26.3".into(),
            },
            TrayAction::PostgresStart("17".into()),
            TrayAction::PostgresStop("18.7.0".into()),
            TrayAction::ServiceStart {
                tool: ToolId::Mailpit,
                version: "1.34.0".into(),
            },
            TrayAction::ServiceStop {
                tool: ToolId::Nginx,
                version: "1.27.5".into(),
            },
            TrayAction::Refresh,
            TrayAction::RebuildShims,
            TrayAction::CheckUpdates,
            TrayAction::Quit,
        ];

        for action in cases {
            let id = action.to_menu_id();
            assert_eq!(TrayAction::from_menu_id(&id), Some(action));
        }
    }
}
