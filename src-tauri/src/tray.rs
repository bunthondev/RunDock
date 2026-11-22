use crate::AppState;
use manage_apps_core::{ToolId, ToolManager};
use serde::Serialize;
use std::str::FromStr;
use std::sync::Arc;
use tauri::image::Image;
use tauri::menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, Wry};

pub const TRAY_ID: &str = "manage-apps-tray";

#[derive(Debug, Clone, Serialize)]
pub struct TrayNotification {
    pub message: Option<String>,
    pub level: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    OpenApp,
    OpenTool(ToolId),
    SwitchVersion { tool: ToolId, version: String },
    PostgresStart(String),
    PostgresStop(String),
    PostgresStartAll,
    PostgresStopAll,
    Refresh,
    RebuildShims,
    Quit,
}

impl TrayAction {
    pub fn to_menu_id(&self) -> String {
        match self {
            TrayAction::OpenApp => "tray:open".into(),
            TrayAction::OpenTool(tool) => format!("tray:open_tool:{}", tool.as_str()),
            TrayAction::SwitchVersion { tool, version } => {
                format!("tray:use:{}:{version}", tool.as_str())
            }
            TrayAction::PostgresStart(ver) => format!("tray:pg_start:{ver}"),
            TrayAction::PostgresStop(ver) => format!("tray:pg_stop:{ver}"),
            TrayAction::PostgresStartAll => "tray:pg_start_all".into(),
            TrayAction::PostgresStopAll => "tray:pg_stop_all".into(),
            TrayAction::Refresh => "tray:refresh".into(),
            TrayAction::RebuildShims => "tray:reshim".into(),
            TrayAction::Quit => "tray:quit".into(),
        }
    }

    pub fn from_menu_id(id: &str) -> Option<Self> {
        match id {
            "tray:open" => Some(TrayAction::OpenApp),
            "tray:pg_start_all" => Some(TrayAction::PostgresStartAll),
            "tray:pg_stop_all" => Some(TrayAction::PostgresStopAll),
            "tray:refresh" => Some(TrayAction::Refresh),
            "tray:reshim" => Some(TrayAction::RebuildShims),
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

fn build_tray_menu(
    app: &AppHandle<Wry>,
    manager: &ToolManager,
) -> tauri::Result<(Menu<Wry>, String)> {
    let overviews = manager.overview().unwrap_or_default();

    let mut menu_builder = MenuBuilder::new(app);

    let open_item = MenuItemBuilder::with_id(TrayAction::OpenApp.to_menu_id(), "Open ManageApps")
        .build(app)?;
    menu_builder = menu_builder.item(&open_item).separator();

    // Section 1: Runtimes & Tools Quick Switcher
    let runtimes_header = MenuItemBuilder::new("Runtimes & Versions")
        .enabled(false)
        .build(app)?;
    menu_builder = menu_builder.item(&runtimes_header);

    let mut active_count = 0usize;
    let mut pg_services = Vec::new();

    for ov in &overviews {
        let tool = ov.metadata.id;
        if ov.active_version.is_some() {
            active_count += 1;
        }
        if tool == ToolId::Postgres {
            pg_services.extend(ov.postgres_services.clone());
        }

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
    }

    // Section 2: PostgreSQL Services
    menu_builder = menu_builder.separator();
    let pg_header = MenuItemBuilder::new("PostgreSQL Services")
        .enabled(false)
        .build(app)?;
    menu_builder = menu_builder.item(&pg_header);

    let running_pg = pg_services.iter().filter(|s| s.running).count();

    if pg_services.is_empty() {
        let install_pg = MenuItemBuilder::with_id(
            TrayAction::OpenTool(ToolId::Postgres).to_menu_id(),
            "Install PostgreSQL...",
        )
        .build(app)?;
        menu_builder = menu_builder.item(&install_pg);
    } else {
        for svc in &pg_services {
            let (id, text) = if svc.running {
                (
                    TrayAction::PostgresStop(svc.version.clone()).to_menu_id(),
                    format!("● PG {}  (:{}) — Stop", svc.version, svc.port),
                )
            } else {
                (
                    TrayAction::PostgresStart(svc.version.clone()).to_menu_id(),
                    format!("○ PG {}  (:{}) — Start", svc.version, svc.port),
                )
            };
            let item = MenuItemBuilder::with_id(id, text).build(app)?;
            menu_builder = menu_builder.item(&item);
        }

        if pg_services.len() > 1 {
            let start_all = MenuItemBuilder::with_id(
                TrayAction::PostgresStartAll.to_menu_id(),
                "Start All PostgreSQL",
            )
            .enabled(running_pg < pg_services.len())
            .build(app)?;
            let stop_all = MenuItemBuilder::with_id(
                TrayAction::PostgresStopAll.to_menu_id(),
                "Stop All PostgreSQL",
            )
            .enabled(running_pg > 0)
            .build(app)?;
            menu_builder = menu_builder.item(&start_all).item(&stop_all);
        }
    }

    // Section 3: Utilities & Quit
    let refresh_item =
        MenuItemBuilder::with_id(TrayAction::Refresh.to_menu_id(), "Refresh Status").build(app)?;
    let reshim_item =
        MenuItemBuilder::with_id(TrayAction::RebuildShims.to_menu_id(), "Rebuild Shims")
            .build(app)?;
    let quit_item =
        MenuItemBuilder::with_id(TrayAction::Quit.to_menu_id(), "Quit ManageApps").build(app)?;

    let menu = menu_builder
        .separator()
        .item(&refresh_item)
        .item(&reshim_item)
        .separator()
        .item(&quit_item)
        .build()?;

    let tooltip = if running_pg > 0 {
        format!("ManageApps — {running_pg} PostgreSQL running, {active_count} active")
    } else if active_count > 0 {
        format!("ManageApps — {active_count} runtimes active")
    } else {
        "ManageApps".to_string()
    };

    Ok((menu, tooltip))
}

fn handle_tray_action(app: &AppHandle<Wry>, action: TrayAction) {
    match action {
        TrayAction::OpenApp => {
            show_main_window(app);
            refresh_tray(app);
        }
        TrayAction::OpenTool(tool) => {
            show_main_window(app);
            let _ = app.emit("navigate-tool", tool);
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
        TrayAction::Refresh => TrayNotification {
            message: None,
            level: "success".into(),
        },
        TrayAction::OpenApp | TrayAction::OpenTool(_) | TrayAction::Quit => TrayNotification {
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
            TrayAction::OpenTool(ToolId::Php),
            TrayAction::SwitchVersion {
                tool: ToolId::Node,
                version: "22.14.0".into(),
            },
            TrayAction::PostgresStart("17.12.0".into()),
            TrayAction::PostgresStop("18.7.0".into()),
            TrayAction::PostgresStartAll,
            TrayAction::PostgresStopAll,
            TrayAction::Refresh,
            TrayAction::RebuildShims,
            TrayAction::Quit,
        ];

        for action in cases {
            let id = action.to_menu_id();
            assert_eq!(TrayAction::from_menu_id(&id), Some(action));
        }
    }
}
