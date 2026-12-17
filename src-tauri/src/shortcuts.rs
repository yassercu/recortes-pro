//! Global hotkey registration driven by [`Settings`].

use std::sync::Mutex;

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::actions::Action;
use crate::settings::Settings;
use crate::snipping_key;

/// Accelerator for the physical Print Screen key. The parser uppercases every token, so
/// `"PrintScreen"` reaches `global_hotkey::hotkey::Code::PrintScreen`.
pub const PRINT_SCREEN_ACCELERATOR: &str = "PrintScreen";

/// Fixed Spanish text shown in Settings when Windows or another app holds Print Screen.
pub const PRINT_SCREEN_WARNING: &str = "Windows o otra aplicación ya usa Impr Pant. Desactiva «Usar la tecla Impr Pant para abrir la captura de pantalla» en Configuración de Windows > Accesibilidad > Teclado (o cierra la otra aplicación) y vuelve a guardar.";

/// Shortcut -> action table used by the global shortcut handler, plus the Print Screen
/// warning produced by the last registration pass.
#[derive(Default)]
pub struct HotkeyState {
    bindings: Mutex<Vec<(Shortcut, Action)>>,
    print_screen_warning: Mutex<Option<String>>,
}

/// Builds the Print Screen warning. It exists only when the replacement was requested and
/// the OS refused the key; `reason` is the registration error, kept for the user to see.
#[must_use]
pub fn print_screen_warning(requested: bool, error: Option<&str>) -> Option<String> {
    if !requested {
        return None;
    }
    error.map(|reason| format!("{PRINT_SCREEN_WARNING} Motivo: {reason}."))
}

/// Returns the action bound to a shortcut, if any.
pub fn lookup(app: &AppHandle, shortcut: &Shortcut) -> Option<Action> {
    let state = app.state::<HotkeyState>();
    let bindings = state.bindings.lock().ok()?;
    bindings.iter().find(|(candidate, _)| candidate == shortcut).map(|(_, action)| *action)
}

/// Re-registers every hotkey from settings, replacing the previous set.
///
/// Individual failures (hotkey taken by another process, invalid syntax) are
/// collected and returned so callers can surface them without losing the rest.
pub fn register_all(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let manager = app.global_shortcut();
    manager.unregister_all().map_err(|err| err.to_string())?;

    let mut bindings: Vec<(&str, Action)> = vec![
        (settings.hotkey_show_toolbar.as_str(), Action::ShowToolbar),
        (settings.hotkey_capture_region.as_str(), Action::CaptureRegion),
        (settings.hotkey_capture_window.as_str(), Action::CaptureWindow),
        (settings.hotkey_capture_fullscreen.as_str(), Action::CaptureFullscreen),
        (settings.hotkey_toggle_recording.as_str(), Action::ToggleRecording),
        (settings.hotkey_stop_recording.as_str(), Action::StopRecording),
    ];
    if settings.replace_print_screen {
        bindings.push((PRINT_SCREEN_ACCELERATOR, Action::CaptureRegion));
    }

    let mut registered: Vec<(Shortcut, Action)> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut print_screen_error: Option<String> = None;

    for (combo, action) in bindings {
        if combo.is_empty() {
            continue;
        }
        let shortcut = match combo.parse::<Shortcut>() {
            Ok(shortcut) => shortcut,
            Err(err) => {
                warnings.push(format!("{combo}: sintaxis no válida ({err})"));
                continue;
            }
        };
        if registered.iter().any(|(existing, _)| existing == &shortcut) {
            warnings.push(format!("{combo}: atajo duplicado"));
            continue;
        }
        if let Err(err) = manager.register(shortcut) {
            // Print Screen is commonly grabbed by Windows itself; a failure there must not
            // skip the remaining hotkeys. It is surfaced through its own warning instead.
            if combo == PRINT_SCREEN_ACCELERATOR {
                eprintln!("[shortcuts] Impr Pant no disponible: {err}");
                print_screen_error = Some(err.to_string());
            } else {
                warnings.push(format!("{combo}: {err}"));
            }
            continue;
        }
        registered.push((shortcut, action));
    }

    let state = app.state::<HotkeyState>();
    *state.bindings.lock().map_err(|_| "estado de atajos bloqueado".to_string())? = registered;
    *state
        .print_screen_warning
        .lock()
        .map_err(|_| "estado de atajos bloqueado".to_string())? =
        print_screen_warning(settings.replace_print_screen, print_screen_error.as_deref());

    if warnings.is_empty() {
        Ok(())
    } else {
        Err(format!("atajos no registrados — {}", warnings.join("; ")))
    }
}

/// True when the last registration pass left Print Screen registered. Callers must also
/// check whether the replacement is enabled.
pub fn print_screen_registered(app: &AppHandle) -> Result<bool, String> {
    let state = app.state::<HotkeyState>();
    let warning = state
        .print_screen_warning
        .lock()
        .map_err(|_| "estado de atajos bloqueado".to_string())?;
    Ok(warning.is_none())
}

/// Joins the warnings that apply at once into one message; `None` when there are none.
#[must_use]
pub fn join_warnings(parts: Vec<String>) -> Option<String> {
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

/// Returns the Print Screen warnings for the Settings page: registration failure and
/// failure to change the Windows Print Screen switch.
#[tauri::command]
pub fn get_print_screen_warning(app: AppHandle) -> Result<Option<String>, String> {
    let state = app.state::<HotkeyState>();
    let registration = state
        .print_screen_warning
        .lock()
        .map_err(|_| "estado de atajos bloqueado".to_string())?
        .clone();
    let snipping = snipping_key::warning(&app)?;
    Ok(join_warnings(registration.into_iter().chain(snipping).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri_plugin_global_shortcut::Code;

    #[test]
    fn print_screen_warning_appears_only_when_replacement_fails() {
        let warning = print_screen_warning(true, Some("HotKey already registered"))
            .expect("aviso cuando Impr Pant falla");
        assert!(warning.starts_with(PRINT_SCREEN_WARNING));
        assert!(warning.contains("HotKey already registered"));
        assert_eq!(print_screen_warning(true, None), None);
    }

    #[test]
    fn join_warnings_keeps_every_message_or_none() {
        assert_eq!(join_warnings(Vec::new()), None);
        assert_eq!(
            join_warnings(vec!["uno".into(), "dos".into()]),
            Some("uno dos".to_string())
        );
    }

    #[test]
    fn print_screen_warning_is_cleared_when_replacement_is_off() {
        assert_eq!(print_screen_warning(false, Some("boom")), None);
        assert_eq!(print_screen_warning(false, None), None);
    }

    /// Parsing is pure, so the Print Screen accelerator is testable without a real key.
    #[test]
    fn print_screen_accelerator_parses_to_a_bare_key() {
        let shortcut: Shortcut = PRINT_SCREEN_ACCELERATOR.parse().expect("Impr Pant es válido");
        assert_eq!(shortcut.key, Code::PrintScreen);
        assert!(shortcut.mods.is_empty());
    }
}
