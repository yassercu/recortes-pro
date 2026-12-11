//! Central action dispatch used by the toolbar UI, tray, hotkeys and deep links.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_notification::NotificationExt;

use crate::capture::{self, CaptureMode};

/// Everything the app can be asked to do from outside the webview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    ShowToolbar,
    CaptureRegion,
    CaptureWindow,
    CaptureFullscreen,
    ToggleRecording,
    OpenSettings,
}

impl Action {
    pub const fn label(self) -> &'static str {
        match self {
            Self::ShowToolbar => "Abrir barra",
            Self::CaptureRegion => "Capturar región",
            Self::CaptureWindow => "Capturar ventana",
            Self::CaptureFullscreen => "Capturar pantalla completa",
            Self::ToggleRecording => "Iniciar/detener grabación",
            Self::OpenSettings => "Ajustes",
        }
    }

    /// Maps a deep-link `mode` value to an action.
    pub fn from_mode(mode: &str) -> Option<Self> {
        match mode.trim().to_ascii_lowercase().as_str() {
            "region" => Some(Self::CaptureRegion),
            "window" => Some(Self::CaptureWindow),
            "fullscreen" => Some(Self::CaptureFullscreen),
            "record" => Some(Self::ToggleRecording),
            "toolbar" => Some(Self::ShowToolbar),
            "settings" => Some(Self::OpenSettings),
            _ => None,
        }
    }
}

/// Runs an action. Recording is still a stub until batch 4.
pub fn dispatch(app: &AppHandle, action: Action) -> Result<(), String> {
    match action {
        Action::ShowToolbar => show_toolbar(app),
        Action::OpenSettings => open_settings(app),
        Action::CaptureRegion => {
            capture::request(app, CaptureMode::Region).map_err(|err| err.to_string())
        }
        Action::CaptureWindow => {
            capture::request(app, CaptureMode::Window).map_err(|err| err.to_string())
        }
        Action::CaptureFullscreen => {
            capture::request(app, CaptureMode::Fullscreen).map_err(|err| err.to_string())
        }
        Action::ToggleRecording => {
            eprintln!("[actions] {} solicitado (pendiente de implementar)", action.label());
            let _ = app.emit("action-requested", action);
            app.notification()
                .builder()
                .title("Recortes Pro")
                .body(format!("{}: aún no implementado", action.label()))
                .show()
                .map_err(|err| err.to_string())
        }
    }
}

fn main_window(app: &AppHandle) -> Result<tauri::WebviewWindow, String> {
    app.get_webview_window("main")
        .ok_or_else(|| "ventana principal no encontrada".to_string())
}

/// Centers the toolbar at the top of the primary monitor.
pub fn position_toolbar(app: &AppHandle) -> Result<(), String> {
    let window = main_window(app)?;
    let Some(monitor) = window.primary_monitor().map_err(|err| err.to_string())? else {
        return Ok(());
    };

    let monitor_pos = monitor.position();
    let monitor_size = monitor.size();
    let window_size = window.outer_size().map_err(|err| err.to_string())?;

    let x = monitor_pos.x + (monitor_size.width as i32 - window_size.width as i32) / 2;
    // Physical pixels: keep a visual ~24px gap regardless of the display scale.
    let gap = (24.0 * monitor.scale_factor()) as i32;
    let y = monitor_pos.y + gap;

    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|err| err.to_string())
}

pub fn show_toolbar(app: &AppHandle) -> Result<(), String> {
    let window = main_window(app)?;
    position_toolbar(app)?;
    window.show().map_err(|err| err.to_string())?;
    window.set_focus().map_err(|err| err.to_string())
}

pub fn hide_toolbar(app: &AppHandle) -> Result<(), String> {
    main_window(app)?.hide().map_err(|err| err.to_string())
}

/// Tray left-click behaviour: hide when focused and visible, otherwise show.
pub fn toggle_toolbar(app: &AppHandle) -> Result<(), String> {
    let window = main_window(app)?;
    let visible = window.is_visible().map_err(|err| err.to_string())?;
    let focused = window.is_focused().map_err(|err| err.to_string())?;
    if visible && focused {
        hide_toolbar(app)
    } else {
        show_toolbar(app)
    }
}

fn open_settings(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("settings") {
        window.show().map_err(|err| err.to_string())?;
        return window.set_focus().map_err(|err| err.to_string());
    }

    WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("settings.html".into()))
        .title("Ajustes — Recortes Pro")
        .inner_size(480.0, 620.0)
        .min_inner_size(440.0, 540.0)
        .resizable(true)
        .center()
        .build()
        .map(|_| ())
        .map_err(|err| format!("no se pudo abrir ajustes: {err}"))
}

#[tauri::command]
pub fn run_action(app: AppHandle, action: Action) -> Result<(), String> {
    dispatch(&app, action)
}

#[tauri::command]
pub fn hide_toolbar_cmd(app: AppHandle) -> Result<(), String> {
    hide_toolbar(&app)
}

#[tauri::command]
pub fn toggle_toolbar_cmd(app: AppHandle) -> Result<(), String> {
    toggle_toolbar(&app)
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}
