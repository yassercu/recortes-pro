//! System tray icon and menu (SPEC §10).

use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::actions::{self, Action};

/// Keeps the recording item around so its label can follow the recording state.
#[derive(Default)]
pub struct TrayState(Mutex<Option<MenuItem<Wry>>>);

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let region = MenuItem::with_id(app, "capture-region", "Capturar región", true, None::<&str>)?;
    let window = MenuItem::with_id(app, "capture-window", "Capturar ventana", true, None::<&str>)?;
    let fullscreen =
        MenuItem::with_id(app, "capture-fullscreen", "Pantalla completa", true, None::<&str>)?;
    let record =
        MenuItem::with_id(app, "toggle-recording", "Iniciar grabación", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "open-settings", "Ajustes…", true, None::<&str>)?;
    let browsers =
        MenuItem::with_id(app, "open-welcome", "Integrar con navegador…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Salir", true, None::<&str>)?;
    let separator_top = PredefinedMenuItem::separator(app)?;
    let separator_mid = PredefinedMenuItem::separator(app)?;
    let separator_bottom = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(
        app,
        &[
            &region,
            &window,
            &fullscreen,
            &separator_top,
            &record,
            &separator_mid,
            &settings,
            &browsers,
            &separator_bottom,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("recortes-tray")
        .tooltip("Recortes Pro")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            if event.id().as_ref() == "quit" {
                app.exit(0);
                return;
            }
            if event.id().as_ref() == "open-welcome" {
                if let Err(err) = actions::open_welcome(app, Some(2)) {
                    eprintln!("[tray] {err}");
                }
                return;
            }
            if let Some(action) = action_for(event.id().as_ref()) {
                if let Err(err) = actions::dispatch(app, action) {
                    eprintln!("[tray] {err}");
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if let Err(err) = actions::toggle_toolbar(tray.app_handle()) {
                    eprintln!("[tray] {err}");
                }
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    // Keep a handle so `set_recording` can retitle the item.
    app.manage(TrayState(Mutex::new(Some(record))));
    Ok(())
}

fn action_for(id: &str) -> Option<Action> {
    match id {
        "capture-region" => Some(Action::CaptureRegion),
        "capture-window" => Some(Action::CaptureWindow),
        "capture-fullscreen" => Some(Action::CaptureFullscreen),
        "toggle-recording" => Some(Action::ToggleRecording),
        "open-settings" => Some(Action::OpenSettings),
        _ => None,
    }
}

/// Mirrors the recording state on the tray item label.
pub fn set_recording(app: &AppHandle, recording: bool) {
    let Some(state) = app.try_state::<TrayState>() else {
        return;
    };
    let Ok(guard) = state.0.lock() else {
        return;
    };
    let Some(item) = guard.as_ref() else {
        return;
    };
    let label = if recording { "Detener grabación" } else { "Iniciar grabación" };
    if let Err(err) = item.set_text(label) {
        eprintln!("[tray] no se pudo actualizar la etiqueta de grabación: {err}");
    }
}
