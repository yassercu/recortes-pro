//! Update checks and installation against GitHub Releases (SPEC §14).
//!
//! The check runs in the background at startup (at most once a day) and on demand from
//! Settings and the tray. Every path answers with a message: a failed check must never
//! leave the user waiting or guessing.

use std::env;
use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_store::StoreExt;
use tauri_plugin_updater::{Update, Updater, UpdaterExt};
use url::Url;

use crate::tray;

/// Store file holding the update bookkeeping (kept apart from `settings.json`).
const STORE_FILE: &str = "updater.json";
/// Key with the RFC 3339 timestamp of the last automatic check.
const LAST_CHECK_KEY: &str = "lastCheck";
/// A check or a download that takes longer than this is reported as a failure.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// Minimum hours between two automatic startup checks.
const CHECK_INTERVAL_HOURS: i64 = 24;

/// Result of a check, serialised for the frontend.
///
/// `Failed` carries the reason so the UI can always show something instead of hanging.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "state", content = "data")]
pub enum UpdateCheck {
    UpToDate {
        #[serde(rename = "currentVersion")]
        current_version: String,
    },
    Available {
        #[serde(rename = "currentVersion")]
        current_version: String,
        version: String,
        notes: Option<String>,
    },
    Failed {
        #[serde(rename = "currentVersion")]
        current_version: String,
        message: String,
    },
}

/// Progress pushed to the Settings window while an update downloads.
#[derive(Clone, Serialize)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
pub enum DownloadEvent {
    Started {
        #[serde(rename = "contentLength")]
        content_length: Option<u64>,
    },
    Progress {
        #[serde(rename = "chunkLength")]
        chunk_length: usize,
    },
    Finished,
}

/// The update found by the last check, kept until the user installs it.
#[derive(Default)]
pub struct PendingUpdate(pub Mutex<Option<Update>>);

/// Development override for the update endpoint (local manifests while testing).
fn endpoint_override() -> Option<Url> {
    let raw = env::var("GUINO_UPDATE_ENDPOINT").ok()?;
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    match Url::parse(raw) {
        Ok(url) => Some(url),
        Err(err) => {
            eprintln!("[updater] GUINO_UPDATE_ENDPOINT no es una URL válida: {err}");
            None
        }
    }
}

fn build_updater(app: &AppHandle) -> Result<Updater, String> {
    let mut builder = app.updater_builder().timeout(REQUEST_TIMEOUT);
    if let Some(url) = endpoint_override() {
        builder = builder.endpoints(vec![url]).map_err(|err| err.to_string())?;
    }
    builder.build().map_err(|err| err.to_string())
}

/// Version of the running binary, as reported by the bundle metadata.
#[must_use]
pub fn current_version(app: &AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Runs the check against the configured endpoints.
pub async fn run_check(app: &AppHandle) -> Result<Option<Update>, String> {
    build_updater(app)?.check().await.map_err(|err| err.to_string())
}

/// Timestamp of the last automatic check, or `None` when it never ran.
#[must_use]
pub fn load_last_check(app: &AppHandle) -> Option<String> {
    let store = app.store(STORE_FILE).ok()?;
    store.get(LAST_CHECK_KEY)?.as_str().map(str::to_string)
}

fn save_last_check(app: &AppHandle, when: &DateTime<Utc>) -> Result<(), String> {
    let store = app.store(STORE_FILE).map_err(|err| err.to_string())?;
    store.set(LAST_CHECK_KEY, serde_json::Value::String(when.to_rfc3339()));
    store.save().map_err(|err| err.to_string())
}

/// Whether the automatic startup check is due: never ran, or older than the interval.
#[must_use]
pub fn check_due(last: Option<&str>, now: &DateTime<Utc>) -> bool {
    let Some(last) = last.and_then(|value| DateTime::parse_from_rfc3339(value).ok()) else {
        return true;
    };
    now.signed_duration_since(last.with_timezone(&Utc)).num_hours() >= CHECK_INTERVAL_HOURS
}

fn has_pending(pending: &PendingUpdate) -> bool {
    pending.0.lock().map(|guard| guard.is_some()).unwrap_or(false)
}

fn remember(pending: &PendingUpdate, update: Update) {
    if let Ok(mut guard) = pending.0.lock() {
        *guard = Some(update);
    }
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    if let Err(err) = app.notification().builder().title(title).body(body).show() {
        eprintln!("[updater] no se pudo avisar: {err}");
    }
}

/// Downloads and installs the pending update. On Windows the app exits when the installer
/// takes over, so nothing runs afterwards.
pub async fn install(
    pending: &PendingUpdate,
    on_event: Option<tauri::ipc::Channel<DownloadEvent>>,
) -> Result<(), String> {
    let update = {
        let mut guard =
            pending.0.lock().map_err(|_| "el estado de la actualización no está disponible")?;
        guard.take()
    };
    let Some(update) = update else {
        return Err("no hay ninguna actualización pendiente".to_string());
    };

    let mut started = false;
    update
        .download_and_install(
            |chunk_length, content_length| {
                let Some(channel) = on_event.as_ref() else {
                    return;
                };
                if !started {
                    started = true;
                    let _ = channel.send(DownloadEvent::Started { content_length });
                }
                let _ = channel.send(DownloadEvent::Progress { chunk_length });
            },
            || {
                if let Some(channel) = on_event.as_ref() {
                    let _ = channel.send(DownloadEvent::Finished);
                }
            },
        )
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> UpdateCheck {
    let current = current_version(&app);
    match run_check(&app).await {
        Ok(Some(update)) => {
            let version = update.version.to_string();
            let notes = update.body.clone();
            if let Some(pending) = app.try_state::<PendingUpdate>() {
                remember(&pending, update);
            }
            UpdateCheck::Available { current_version: current, version, notes }
        }
        Ok(None) => UpdateCheck::UpToDate { current_version: current },
        Err(message) => UpdateCheck::Failed { current_version: current, message },
    }
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    on_event: tauri::ipc::Channel<DownloadEvent>,
) -> Result<(), String> {
    let Some(pending) = app.try_state::<PendingUpdate>() else {
        return Err("el estado de la actualización no está disponible".to_string());
    };
    install(&pending, Some(on_event)).await
}

/// Tray entry point: installs when an update is already pending, otherwise checks and
/// reports the result with a notification.
pub async fn tray_update(app: &AppHandle) {
    let Some(pending) = app.try_state::<PendingUpdate>() else {
        return;
    };

    if has_pending(&pending) {
        if let Err(err) = install(&pending, None).await {
            eprintln!("[updater] {err}");
            notify(app, "No se pudo instalar", &err);
        }
        return;
    }

    match run_check(app).await {
        Ok(Some(update)) => {
            let version = update.version.to_string();
            remember(&pending, update);
            tray::refresh_update(app, Some(&version));
            notify(app, "Actualización disponible", &ready_body(&version));
        }
        Ok(None) => notify(app, "guiño", "Ya tienes la última versión instalada."),
        Err(err) => {
            eprintln!("[updater] {err}");
            notify(app, "No se pudo comprobar", &err);
        }
    }
}

/// Background startup check: at most once a day, never blocks the shell and never shows
/// a window. When it finds an update it only labels the tray and notifies.
pub fn spawn_startup_check(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let now = Utc::now();
        if !check_due(load_last_check(&app).as_deref(), &now) {
            return;
        }
        if let Err(err) = save_last_check(&app, &now) {
            eprintln!("[updater] {err}");
        }
        match run_check(&app).await {
            Ok(Some(update)) => {
                let version = update.version.to_string();
                if let Some(pending) = app.try_state::<PendingUpdate>() {
                    remember(&pending, update);
                }
                tray::refresh_update(&app, Some(&version));
                notify(&app, "Actualización disponible", &ready_body(&version));
                // Test hook: compiled out of release builds, so the shipped app can never
                // install without a click.
                #[cfg(debug_assertions)]
                if env::var("GUINO_UPDATE_AUTOINSTALL").as_deref() == Ok("1") {
                    if let Some(pending) = app.try_state::<PendingUpdate>() {
                        if let Err(err) = install(&pending, None).await {
                            eprintln!("[updater] autoinstalación: {err}");
                        }
                    }
                }
            }
            Ok(None) => {}
            Err(err) => eprintln!("[updater] {err}"),
        }
    });
}

fn ready_body(version: &str) -> String {
    format!("guiño {version} está listo para instalar. Ábrelo desde la bandeja o desde Ajustes.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(hour: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 18, hour, 0, 0).single().expect("fecha válida")
    }

    #[test]
    fn a_missing_check_is_due() {
        assert!(check_due(None, &at(9)));
    }

    #[test]
    fn an_old_check_is_due() {
        assert!(check_due(Some("2026-12-17T08:00:00+00:00"), &at(9)));
    }

    #[test]
    fn a_recent_check_is_not_due() {
        assert!(!check_due(Some("2026-12-18T08:00:00+00:00"), &at(9)));
        assert!(!check_due(Some("2026-12-17T10:00:00+00:00"), &at(9)));
    }

    #[test]
    fn an_unparsable_timestamp_is_due() {
        assert!(check_due(Some("no-es-fecha"), &at(9)));
    }

    #[test]
    fn the_payload_is_tagged_and_camel_cased() {
        let json = serde_json::to_value(UpdateCheck::Available {
            current_version: "0.2.0".into(),
            version: "0.2.1".into(),
            notes: None,
        })
        .expect("serializar");
        assert_eq!(json["state"], "available");
        assert_eq!(json["data"]["currentVersion"], "0.2.0");
        assert_eq!(json["data"]["version"], "0.2.1");
        assert!(json["data"]["notes"].is_null());
    }

    #[test]
    fn a_failure_carries_its_message() {
        let json = serde_json::to_value(UpdateCheck::Failed {
            current_version: "0.2.0".into(),
            message: "sin red".into(),
        })
        .expect("serializar");
        assert_eq!(json["state"], "failed");
        assert_eq!(json["data"]["message"], "sin red");
    }
}