//! In-app updates from GitHub Releases.
//!
//! On launch RunDock checks quietly at most once a day and only speaks up when a newer,
//! not-skipped version exists. "Check for Updates…" (tray menu / Settings) always reports
//! the result. Updates are verified against the minisign public key in `tauri.conf.json`
//! before they are installed, then the app relaunches itself.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind, MessageDialogResult};
use tauri_plugin_updater::{Update, UpdaterExt};

const RELEASES_PAGE: &str = "https://github.com/bunthondev/RunDock/releases/latest";
const DAY_SECS: u64 = 86_400;
const INSTALL: &str = "Install and Relaunch";
const LATER: &str = "Later";
const SKIP: &str = "Skip This Version";

#[derive(Default, Serialize, Deserialize)]
struct UpdateState {
    last_check: Option<u64>,
    skipped_version: Option<String>,
}

#[derive(Clone, Serialize)]
struct UpdateProgress {
    stage: String,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn state_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|d| d.join("update-state.json"))
}

fn load_state(app: &AppHandle) -> UpdateState {
    state_path(app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(app: &AppHandle, state: &UpdateState) {
    if let Some(path) = state_path(app) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(state) {
            let _ = std::fs::write(path, json);
        }
    }
}

fn emit_stage(app: &AppHandle, stage: &str) {
    let _ = app.emit(
        "update-progress",
        UpdateProgress {
            stage: stage.to_string(),
        },
    );
}

async fn ask(
    app: &AppHandle,
    title: &str,
    message: String,
    kind: MessageDialogKind,
    buttons: MessageDialogButtons,
) -> MessageDialogResult {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .message(message)
        .title(title)
        .kind(kind)
        .buttons(buttons)
        .show_with_result(move |r| {
            let _ = tx.send(r);
        });
    rx.await.unwrap_or(MessageDialogResult::Cancel)
}

fn open_releases_page() {
    let _ = std::process::Command::new("/usr/bin/open")
        .arg(RELEASES_PAGE)
        .spawn();
}

/// Launch check: at most once a day, silent unless something newer exists and was not skipped.
pub fn check_quietly_if_due(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = load_state(&app);
        if state
            .last_check
            .is_some_and(|t| now().saturating_sub(t) < DAY_SECS)
        {
            return;
        }
        let Ok(updater) = app.updater() else { return };
        let Ok(found) = updater.check().await else { return };
        let mut state = load_state(&app);
        state.last_check = Some(now());
        save_state(&app, &state);
        if let Some(update) = found {
            if state.skipped_version.as_deref() != Some(update.version.as_str()) {
                offer(&app, update, true).await;
            }
        }
    });
}

/// Menu / Settings action: always reports the result, including "up to date" and errors.
pub fn check_interactively(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let current = app.package_info().version.to_string();
        let result = match app.updater() {
            Ok(u) => u.check().await,
            Err(e) => Err(e),
        };
        match result {
            Ok(found) => {
                let mut state = load_state(&app);
                state.last_check = Some(now());
                save_state(&app, &state);
                match found {
                    Some(update) => offer(&app, update, false).await,
                    None => {
                        ask(
                            &app,
                            "You're up to date",
                            format!("RunDock {current} is the latest version."),
                            MessageDialogKind::Info,
                            MessageDialogButtons::Ok,
                        )
                        .await;
                    }
                }
            }
            Err(e) => {
                let r = ask(
                    &app,
                    "Could not check for updates",
                    e.to_string(),
                    MessageDialogKind::Warning,
                    MessageDialogButtons::OkCancelCustom(
                        "OK".into(),
                        "Open Releases Page".into(),
                    ),
                )
                .await;
                if matches!(&r, MessageDialogResult::Custom(s) if s == "Open Releases Page") {
                    open_releases_page();
                }
            }
        }
    });
}

async fn offer(app: &AppHandle, update: Update, allow_skip: bool) {
    let mut text = format!(
        "You have {}. The update is installed in place and RunDock reopens by itself.",
        update.current_version
    );
    if let Some(notes) = update.body.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        text.push_str("\n\n");
        text.extend(notes.chars().take(600));
    }
    let buttons = if allow_skip {
        MessageDialogButtons::YesNoCancelCustom(INSTALL.into(), SKIP.into(), LATER.into())
    } else {
        MessageDialogButtons::OkCancelCustom(INSTALL.into(), LATER.into())
    };
    let title = format!("RunDock {} is available", update.version);
    let choice = ask(app, &title, text, MessageDialogKind::Info, buttons).await;

    let picked = |label: &str| match &choice {
        MessageDialogResult::Custom(s) => s == label,
        MessageDialogResult::Yes | MessageDialogResult::Ok => label == INSTALL,
        MessageDialogResult::No => label == SKIP,
        _ => false,
    };

    if picked(INSTALL) {
        install_and_relaunch(app, update).await;
    } else if allow_skip && picked(SKIP) {
        let mut state = load_state(app);
        state.skipped_version = Some(update.version.clone());
        save_state(app, &state);
    }
}

async fn install_and_relaunch(app: &AppHandle, update: Update) {
    emit_stage(app, &format!("Downloading RunDock {}…", update.version));
    let mut downloaded: usize = 0;
    let mut last_pct: u64 = 0;
    let progress_app = app.clone();
    let finished_app = app.clone();
    let result = update
        .download_and_install(
            |chunk, total| {
                downloaded += chunk;
                if let Some(total) = total.filter(|t| *t > 0) {
                    let pct = (downloaded as u64 * 100 / total).min(100);
                    if pct >= last_pct + 10 {
                        last_pct = pct;
                        emit_stage(&progress_app, &format!("Downloading update… {pct}%"));
                    }
                }
            },
            || emit_stage(&finished_app, "Installing update…"),
        )
        .await;

    match result {
        Ok(()) => {
            emit_stage(app, "Relaunching…");
            app.restart();
        }
        Err(e) => {
            let r = ask(
                app,
                "Could not install the update",
                format!("{e}\n\nYou can download it and replace the app yourself."),
                MessageDialogKind::Warning,
                MessageDialogButtons::OkCancelCustom("Download Manually".into(), "Cancel".into()),
            )
            .await;
            if matches!(&r, MessageDialogResult::Custom(s) if s == "Download Manually")
                || matches!(r, MessageDialogResult::Ok)
            {
                open_releases_page();
            }
        }
    }
}
