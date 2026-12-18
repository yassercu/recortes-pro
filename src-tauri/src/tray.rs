//! System tray icon and menu (SPEC §10).

use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::actions::{self, Action};
use crate::settings::{self, Settings};

/// Menu items whose labels quote the configured hotkeys.
struct Items {
    region: MenuItem<Wry>,
    window: MenuItem<Wry>,
    fullscreen: MenuItem<Wry>,
    record: MenuItem<Wry>,
    stop: MenuItem<Wry>,
    /// «Buscar actualizaciones…» or «Actualizar a X.Y.Z» once an update is pending.
    update: MenuItem<Wry>,
}

/// Tray label while no update is pending.
pub const UPDATE_CHECK_LABEL: &str = "Buscar actualizaciones…";

/// Keeps the hotkey-bearing items plus the recording flag so labels can be rebuilt.
#[derive(Default)]
pub struct TrayState {
    items: Mutex<Option<Items>>,
    recording: Mutex<bool>,
}

/// `Etiqueta — Ctrl+Alt+X`, or the bare label when the hotkey is unset.
fn hotkey_suffix(label: &str, hotkey: &str) -> String {
    let hotkey = hotkey.trim();
    if hotkey.is_empty() {
        label.to_string()
    } else {
        format!("{label} — {hotkey}")
    }
}

fn region_label(settings: &Settings) -> String {
    hotkey_suffix("Capturar región", &settings.hotkey_capture_region)
}

fn window_label(settings: &Settings) -> String {
    hotkey_suffix("Capturar ventana", &settings.hotkey_capture_window)
}

fn fullscreen_label(settings: &Settings) -> String {
    hotkey_suffix("Pantalla completa", &settings.hotkey_capture_fullscreen)
}

fn record_label(settings: &Settings, recording: bool) -> String {
    let verb = if recording { "Detener grabación" } else { "Iniciar grabación" };
    hotkey_suffix(verb, &settings.hotkey_toggle_recording)
}

fn stop_label(settings: &Settings) -> String {
    hotkey_suffix("Parar grabación", &settings.hotkey_stop_recording)
}

/// Tray tooltip listing every hotkey.
///
/// Windows truncates the tooltip at 127 characters; the default set uses 116, so the
/// labels stay short (one line per action) instead of reusing the menu wording.
#[must_use]
pub fn tooltip_for(settings: &Settings) -> String {
    format!(
        "guiño\n{} Barra\n{} Región\n{} Ventana\n{} Completa\n{} Grabar · {} Parar",
        settings.hotkey_show_toolbar,
        settings.hotkey_capture_region,
        settings.hotkey_capture_window,
        settings.hotkey_capture_fullscreen,
        settings.hotkey_toggle_recording,
        settings.hotkey_stop_recording
    )
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let settings = match settings::load(app) {
        Ok(settings) => settings,
        Err(err) => {
            eprintln!("[tray] no se pudo cargar la configuración, se usa la de fábrica: {err}");
            Settings::default()
        }
    };

    let region =
        MenuItem::with_id(app, "capture-region", region_label(&settings), true, None::<&str>)?;
    let window =
        MenuItem::with_id(app, "capture-window", window_label(&settings), true, None::<&str>)?;
    let fullscreen = MenuItem::with_id(
        app,
        "capture-fullscreen",
        fullscreen_label(&settings),
        true,
        None::<&str>,
    )?;
    let record = MenuItem::with_id(
        app,
        "toggle-recording",
        record_label(&settings, false),
        true,
        None::<&str>,
    )?;
    let stop =
        MenuItem::with_id(app, "stop-recording", stop_label(&settings), true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "open-settings", "Ajustes…", true, None::<&str>)?;
    let about = MenuItem::with_id(app, "open-about", "Acerca de guiño", true, None::<&str>)?;
    let update =
        MenuItem::with_id(app, "check-update", UPDATE_CHECK_LABEL, true, None::<&str>)?;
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
            &stop,
            &separator_mid,
            &settings_item,
            &about,
            &update,
            &separator_bottom,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("recortes-tray")
        .tooltip(tooltip_for(&settings))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            if event.id().as_ref() == "quit" {
                app.exit(0);
                return;
            }
            if event.id().as_ref() == "open-about" {
                if let Err(err) = actions::open_about(app) {
                    eprintln!("[tray] {err}");
                }
                return;
            }
            if event.id().as_ref() == "check-update" {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    crate::updater::tray_update(&app).await;
                });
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
    // Keep the handles so `refresh`/`set_recording` can retitle the items.
    app.manage(TrayState {
        items: Mutex::new(Some(Items { region, window, fullscreen, record, stop, update })),
        recording: Mutex::new(false),
    });
    Ok(())
}

fn action_for(id: &str) -> Option<Action> {
    match id {
        "capture-region" => Some(Action::CaptureRegion),
        "capture-window" => Some(Action::CaptureWindow),
        "capture-fullscreen" => Some(Action::CaptureFullscreen),
        "toggle-recording" => Some(Action::ToggleRecording),
        "stop-recording" => Some(Action::StopRecording),
        "open-settings" => Some(Action::OpenSettings),
        _ => None,
    }
}

fn set_text(item: &MenuItem<Wry>, label: &str) {
    if let Err(err) = item.set_text(label) {
        eprintln!("[tray] no se pudo actualizar la etiqueta «{label}»: {err}");
    }
}

/// Rebuilds every hotkey-bearing label and the tooltip after the settings change.
pub fn refresh(app: &AppHandle, settings: &Settings) {
    let Some(state) = app.try_state::<TrayState>() else {
        return;
    };
    let recording = state.recording.lock().map(|flag| *flag).unwrap_or(false);
    if let Ok(guard) = state.items.lock() {
        if let Some(items) = guard.as_ref() {
            set_text(&items.region, &region_label(settings));
            set_text(&items.window, &window_label(settings));
            set_text(&items.fullscreen, &fullscreen_label(settings));
            set_text(&items.record, &record_label(settings, recording));
            set_text(&items.stop, &stop_label(settings));
        }
    } else {
        eprintln!("[tray] no se pudo bloquear el menú para actualizarlo");
    }

    let Some(tray) = app.tray_by_id("recortes-tray") else {
        return;
    };
    if let Err(err) = tray.set_tooltip(Some(tooltip_for(settings))) {
        eprintln!("[tray] no se pudo actualizar el tooltip: {err}");
    }
}

/// Relabels the update item: «Actualizar a X.Y.Z» while an update is pending, otherwise
/// back to «Buscar actualizaciones…».
pub fn refresh_update(app: &AppHandle, version: Option<&str>) {
    let Some(state) = app.try_state::<TrayState>() else {
        return;
    };
    let Ok(guard) = state.items.lock() else {
        eprintln!("[tray] no se pudo bloquear el menú para actualizar la actualización");
        return;
    };
    let Some(items) = guard.as_ref() else {
        return;
    };
    let label = match version {
        Some(version) => format!("Actualizar a {version}"),
        None => UPDATE_CHECK_LABEL.to_string(),
    };
    set_text(&items.update, &label);
}

/// Mirrors the recording state on the tray record item label.
pub fn set_recording(app: &AppHandle, recording: bool) {
    let Some(state) = app.try_state::<TrayState>() else {
        return;
    };
    if let Ok(mut flag) = state.recording.lock() {
        *flag = recording;
    }
    // The label quotes the hotkey, which only lives in the store.
    let hotkey = match settings::load(app) {
        Ok(settings) => settings.hotkey_toggle_recording,
        Err(err) => {
            eprintln!("[tray] no se pudo leer el atajo de grabación: {err}");
            String::new()
        }
    };
    let Ok(guard) = state.items.lock() else {
        eprintln!("[tray] no se pudo bloquear el menú para actualizar la grabación");
        return;
    };
    let Some(items) = guard.as_ref() else {
        return;
    };
    let verb = if recording { "Detener grabación" } else { "Iniciar grabación" };
    set_text(&items.record, &hotkey_suffix(verb, &hotkey));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_lists_every_hotkey_within_the_windows_limit() {
        let tooltip = tooltip_for(&Settings::default());
        assert_eq!(
            tooltip,
            "guiño\nCtrl+Alt+S Barra\nCtrl+Alt+C Región\nCtrl+Alt+V Ventana\n\
             Ctrl+Alt+T Completa\nCtrl+Alt+G Grabar · Ctrl+Alt+P Parar"
        );
        let chars = tooltip.chars().count();
        assert!(chars <= 127, "el tooltip ocupa {chars} caracteres");
    }

    #[test]
    fn labels_quote_the_hotkey_and_drop_the_suffix_when_blank() {
        let settings = Settings::default();
        assert_eq!(region_label(&settings), "Capturar región — Ctrl+Alt+C");
        assert_eq!(window_label(&settings), "Capturar ventana — Ctrl+Alt+V");
        assert_eq!(fullscreen_label(&settings), "Pantalla completa — Ctrl+Alt+T");
        assert_eq!(stop_label(&settings), "Parar grabación — Ctrl+Alt+P");
        assert_eq!(record_label(&settings, false), "Iniciar grabación — Ctrl+Alt+G");
        assert_eq!(record_label(&settings, true), "Detener grabación — Ctrl+Alt+G");

        let blank = Settings { hotkey_stop_recording: "   ".into(), ..Settings::default() };
        assert_eq!(stop_label(&blank), "Parar grabación");
    }

    #[test]
    fn menu_ids_map_to_actions() {
        assert_eq!(action_for("stop-recording"), Some(Action::StopRecording));
        assert_eq!(action_for("toggle-recording"), Some(Action::ToggleRecording));
        assert_eq!(action_for("quit"), None);
    }
}
