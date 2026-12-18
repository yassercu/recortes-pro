//! Central action dispatch used by the toolbar UI, tray and hotkeys.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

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
    StopRecording,
    OpenSettings,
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
        Action::ToggleRecording => crate::record::toggle(app),
        Action::StopRecording => crate::record::stop_only(app),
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

/// Whether the toolbar is currently on screen (used to restore it after a failed capture).
#[must_use]
pub fn toolbar_visible(app: &AppHandle) -> bool {
    main_window(app)
        .and_then(|window| window.is_visible().map_err(|err| err.to_string()))
        .unwrap_or(false)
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

pub fn open_settings(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("settings") {
        window.show().map_err(|err| err.to_string())?;
        return window.set_focus().map_err(|err| err.to_string());
    }

    // Building a WebView2 window on the command thread blocks the event loop: the webview
    // never loads and the invoke never resolves. Build it on a worker thread instead.
    let handle = app.clone();
    std::thread::spawn(move || {
        let builder = WebviewWindowBuilder::new(&handle, "settings", WebviewUrl::App("settings.html".into()))
            .title("Ajustes — guiño")
            .inner_size(480.0, 620.0)
            .min_inner_size(440.0, 540.0)
            .resizable(true)
            .center();
        if let Err(err) = builder.build() {
            eprintln!("[actions] no se pudo abrir ajustes: {err}");
        }
    });
    Ok(())
}

/// Shows the first-run wizard.
pub fn open_welcome(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("welcome") {
        window.show().map_err(|err| err.to_string())?;
        return window.set_focus().map_err(|err| err.to_string());
    }

    // Building a WebView2 window on the command thread blocks the event loop: the webview
    // never loads and the invoke never resolves. Build it on a worker thread instead.
    let handle = app.clone();
    std::thread::spawn(move || {
        let builder = WebviewWindowBuilder::new(&handle, "welcome", WebviewUrl::App("welcome.html".into()))
            .title("Bienvenido — guiño")
            .inner_size(640.0, 520.0)
            .min_inner_size(600.0, 480.0)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .center();
        if let Err(err) = builder.build() {
            eprintln!("[actions] no se pudo abrir el asistente: {err}");
        }
    });
    Ok(())
}

/// Shows the «Acerca de» dialog (version, publisher and copyright).
pub fn open_about(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("about") {
        window.show().map_err(|err| err.to_string())?;
        return window.set_focus().map_err(|err| err.to_string());
    }

    // Same worker-thread rule as the other windows: building on the command thread stalls WebView2.
    let handle = app.clone();
    std::thread::spawn(move || {
        let builder = WebviewWindowBuilder::new(&handle, "about", WebviewUrl::App("about.html".into()))
            .title("Acerca de guiño")
            .inner_size(400.0, 500.0)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .center();
        if let Err(err) = builder.build() {
            eprintln!("[actions] no se pudo abrir Acerca de: {err}");
        }
    });
    Ok(())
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
pub fn open_about_cmd(app: AppHandle) -> Result<(), String> {
    open_about(&app)
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}
