mod tray;
mod updater;

use rundock_core::{
    ActiveToolStatus, DoctorReport, InstallProgress, InstalledVersion, ListeningPort,
    LocalServiceStatus, PostgresServiceStatus, ProjectSummary, RemoteVersion, SetupSnapshot,
    ToolId, ToolManager, ToolOverview, UninstallPlan, shims,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

pub struct AppState {
    pub manager: Arc<ToolManager>,
}

fn map_err(err: rundock_core::Error) -> String {
    err.to_string()
}

#[tauri::command]
fn get_overview(state: State<'_, AppState>) -> Result<Vec<ToolOverview>, String> {
    state.manager.overview().map_err(map_err)
}

#[tauri::command]
async fn get_remote_versions(
    state: State<'_, AppState>,
    tool: ToolId,
    force_refresh: bool,
) -> Result<Vec<RemoteVersion>, String> {
    state
        .manager
        .list_remote(tool, force_refresh)
        .await
        .map_err(map_err)
}

#[tauri::command]
async fn install_version(
    app: AppHandle,
    state: State<'_, AppState>,
    tool: ToolId,
    version: String,
) -> Result<InstalledVersion, String> {
    let installed = state
        .manager
        .install(tool, &version, |progress: InstallProgress| {
            let _ = app.emit("install-progress", &progress);
        })
        .await
        .map_err(map_err)?;
    tray::refresh_tray(&app);
    Ok(installed)
}

#[tauri::command]
fn get_uninstall_plan(
    state: State<'_, AppState>,
    tool: ToolId,
    version: String,
) -> Result<UninstallPlan, String> {
    state
        .manager
        .uninstall_plan(tool, &version)
        .map_err(map_err)
}

#[tauri::command]
async fn uninstall_version(
    app: AppHandle,
    state: State<'_, AppState>,
    tool: ToolId,
    version: String,
) -> Result<String, String> {
    let manager = state.manager.clone();
    let res = tauri::async_runtime::spawn_blocking(move || manager.uninstall(tool, &version))
        .await
        .map_err(|e| e.to_string())?
        .map_err(map_err)?;
    tray::refresh_tray(&app);
    Ok(res)
}

#[tauri::command]
fn set_global_version(
    app: AppHandle,
    state: State<'_, AppState>,
    tool: ToolId,
    version: String,
) -> Result<String, String> {
    let res = state.manager.set_global(tool, &version).map_err(map_err)?;
    tray::refresh_tray(&app);
    Ok(res)
}

#[tauri::command]
fn get_current_status(
    state: State<'_, AppState>,
    cwd: Option<String>,
) -> Result<Vec<ActiveToolStatus>, String> {
    let dir = cwd
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")));
    ToolId::all()
        .iter()
        .map(|&tool| state.manager.resolve_active(tool, &dir))
        .collect::<rundock_core::Result<Vec<_>>>()
        .map_err(map_err)
}

#[tauri::command]
fn list_projects(state: State<'_, AppState>) -> Result<Vec<ProjectSummary>, String> {
    state.manager.list_projects().map_err(map_err)
}

#[tauri::command]
fn add_project(state: State<'_, AppState>, path: String) -> Result<ProjectSummary, String> {
    state
        .manager
        .add_project(std::path::Path::new(&path))
        .map_err(map_err)
}

#[tauri::command]
fn remove_project(state: State<'_, AppState>, path: String) -> Result<(), String> {
    state.manager.remove_project(&path).map_err(map_err)
}

#[tauri::command]
fn save_project_tools(
    state: State<'_, AppState>,
    path: String,
    tools: BTreeMap<ToolId, String>,
) -> Result<ProjectSummary, String> {
    state
        .manager
        .save_project_tools(std::path::Path::new(&path), tools)
        .map_err(map_err)
}

#[tauri::command]
fn get_doctor(state: State<'_, AppState>) -> Result<DoctorReport, String> {
    state.manager.doctor().map_err(map_err)
}

#[tauri::command]
fn rebuild_shims(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let res = state.manager.rebuild_shims().map_err(map_err)?;
    tray::refresh_tray(&app);
    Ok(res)
}

#[tauri::command]
fn configure_shell_zshrc(state: State<'_, AppState>) -> Result<String, String> {
    let rc = shims::configure_zshrc(state.manager.paths()).map_err(map_err)?;
    Ok(rc.to_string_lossy().to_string())
}

#[tauri::command]
fn install_cli_binary(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut candidates = Vec::new();
    if let Some(dir) = current_exe.parent() {
        candidates.push(dir.join("rundock"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("target/release/rundock"));
        candidates.push(cwd.join("target/debug/rundock"));
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.join("target/release/rundock"));
            candidates.push(parent.join("target/debug/rundock"));
        }
    }

    let found = candidates.into_iter().find(|p| p.is_file()).ok_or_else(|| {
        "CLI binary not found yet. Build it first with `cargo build --release -p rundock-cli` or run `rundock setup`."
            .to_string()
    })?;

    let installed = shims::install_cli_binary(state.manager.paths(), &found).map_err(map_err)?;
    state.manager.rebuild_shims().map_err(map_err)?;
    tray::refresh_tray(&app);
    Ok(installed.to_string_lossy().to_string())
}

#[tauri::command]
fn get_keep_in_tray(state: State<'_, AppState>) -> Result<bool, String> {
    state.manager.keep_in_tray().map_err(map_err)
}

#[tauri::command]
fn set_keep_in_tray(state: State<'_, AppState>, enabled: bool) -> Result<bool, String> {
    state.manager.set_keep_in_tray(enabled).map_err(map_err)
}

#[tauri::command]
fn postgres_init(
    app: AppHandle,
    state: State<'_, AppState>,
    version: String,
    port: Option<u16>,
) -> Result<PostgresServiceStatus, String> {
    let res = state.manager.postgres_init(&version, port).map_err(map_err)?;
    tray::refresh_tray(&app);
    Ok(res)
}

#[tauri::command]
fn postgres_start(
    app: AppHandle,
    state: State<'_, AppState>,
    version: String,
) -> Result<PostgresServiceStatus, String> {
    let res = state.manager.postgres_start(&version).map_err(map_err)?;
    tray::refresh_tray(&app);
    Ok(res)
}

#[tauri::command]
fn postgres_stop(
    app: AppHandle,
    state: State<'_, AppState>,
    version: String,
) -> Result<PostgresServiceStatus, String> {
    let res = state.manager.postgres_stop(&version).map_err(map_err)?;
    tray::refresh_tray(&app);
    Ok(res)
}

#[tauri::command]
fn postgres_set_port(
    app: AppHandle,
    state: State<'_, AppState>,
    version: String,
    port: u16,
) -> Result<PostgresServiceStatus, String> {
    let res = state
        .manager
        .postgres_set_port(&version, port)
        .map_err(map_err)?;
    tray::refresh_tray(&app);
    Ok(res)
}

#[tauri::command]
fn postgres_logs(
    state: State<'_, AppState>,
    version: String,
    lines: Option<usize>,
) -> Result<String, String> {
    state
        .manager
        .postgres_logs(&version, lines.unwrap_or(80))
        .map_err(map_err)
}

#[tauri::command]
fn service_start(
    app: AppHandle,
    state: State<'_, AppState>,
    tool: ToolId,
    version: String,
) -> Result<LocalServiceStatus, String> {
    let res = state.manager.service_start(tool, &version).map_err(map_err)?;
    tray::refresh_tray(&app);
    Ok(res)
}

#[tauri::command]
fn service_stop(
    app: AppHandle,
    state: State<'_, AppState>,
    tool: ToolId,
    version: String,
) -> Result<LocalServiceStatus, String> {
    let res = state.manager.service_stop(tool, &version).map_err(map_err)?;
    tray::refresh_tray(&app);
    Ok(res)
}

#[tauri::command]
fn service_set_ports(
    app: AppHandle,
    state: State<'_, AppState>,
    tool: ToolId,
    version: String,
    port: u16,
    secondary_port: Option<u16>,
) -> Result<LocalServiceStatus, String> {
    let res = state
        .manager
        .service_set_ports(tool, &version, port, secondary_port)
        .map_err(map_err)?;
    tray::refresh_tray(&app);
    Ok(res)
}

#[tauri::command]
fn service_logs(
    state: State<'_, AppState>,
    tool: ToolId,
    version: String,
    lines: Option<usize>,
) -> Result<String, String> {
    state
        .manager
        .service_logs(tool, &version, lines.unwrap_or(100))
        .map_err(map_err)
}

#[tauri::command]
fn list_listening_ports(state: State<'_, AppState>) -> Result<Vec<ListeningPort>, String> {
    state.manager.list_listening_ports().map_err(map_err)
}

#[tauri::command]
fn kill_port_process(
    state: State<'_, AppState>,
    pid: u32,
    force: bool,
) -> Result<(), String> {
    state.manager.kill_port_process(pid, force).map_err(map_err)
}

#[tauri::command]
fn export_setup_json(state: State<'_, AppState>) -> Result<String, String> {
    state.manager.export_setup_json().map_err(map_err)
}

#[tauri::command]
fn import_setup_json(
    app: AppHandle,
    state: State<'_, AppState>,
    json: String,
) -> Result<SetupSnapshot, String> {
    let res = state.manager.import_setup_json(&json).map_err(map_err)?;
    tray::refresh_tray(&app);
    Ok(res)
}

#[tauri::command]
fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
fn check_for_updates(app: AppHandle) {
    updater::check_interactively(app);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let manager = Arc::new(
        ToolManager::new().expect("failed to initialize RunDock ToolManager"),
    );
    let tray_manager = manager.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState { manager })
        .setup(move |app| {
            tray::init_tray(app.handle(), tray_manager.clone())?;
            updater::check_quietly_if_due(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                let state = window.app_handle().state::<AppState>();
                if state.manager.keep_in_tray().unwrap_or(true) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
            WindowEvent::Focused(true) => {
                tray::refresh_tray(window.app_handle());
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_overview,
            get_remote_versions,
            install_version,
            get_uninstall_plan,
            uninstall_version,
            set_global_version,
            get_current_status,
            list_projects,
            add_project,
            remove_project,
            save_project_tools,
            get_doctor,
            rebuild_shims,
            configure_shell_zshrc,
            install_cli_binary,
            get_keep_in_tray,
            set_keep_in_tray,
            postgres_init,
            postgres_start,
            postgres_stop,
            postgres_set_port,
            postgres_logs,
            service_start,
            service_stop,
            service_set_ports,
            service_logs,
            list_listening_ports,
            kill_port_process,
            export_setup_json,
            import_setup_json,
            app_version,
            check_for_updates,
        ])
        .run(tauri::generate_context!())
        .expect("error while running RunDock");
}
