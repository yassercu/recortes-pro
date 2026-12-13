//! Global hotkey registration driven by [`Settings`].

use std::sync::Mutex;

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::actions::Action;
use crate::settings::Settings;

/// Accelerator for the physical Print Screen key. The parser uppercases every token, so
/// `"PrintScreen"` reaches `global_hotkey::hotkey::Code::PrintScreen`.
pub const PRINT_SCREEN_ACCELERATOR: &str = "PrintScreen";

/// Shortcut -> action table used by the global shortcut handler.
#[derive(Default)]
pub struct HotkeyState(pub Mutex<Vec<(Shortcut, Action)>>);

/// Returns the action bound to a shortcut, if any.
pub fn lookup(app: &AppHandle, shortcut: &Shortcut) -> Option<Action> {
    let state = app.state::<HotkeyState>();
    let bindings = state.0.lock().ok()?;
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
            // turn into a settings-wide warning nor skip the remaining hotkeys.
            if combo == PRINT_SCREEN_ACCELERATOR {
                eprintln!("[shortcuts] Impr Pant no disponible: {err}");
            } else {
                warnings.push(format!("{combo}: {err}"));
            }
            continue;
        }
        registered.push((shortcut, action));
    }

    let state = app.state::<HotkeyState>();
    *state.0.lock().map_err(|_| "estado de atajos bloqueado".to_string())? = registered;

    if warnings.is_empty() {
        Ok(())
    } else {
        Err(format!("atajos no registrados — {}", warnings.join("; ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri_plugin_global_shortcut::Code;

    /// Parsing is pure, so the Print Screen accelerator is testable without a real key.
    #[test]
    fn print_screen_accelerator_parses_to_a_bare_key() {
        let shortcut: Shortcut = PRINT_SCREEN_ACCELERATOR.parse().expect("Impr Pant es válido");
        assert_eq!(shortcut.key, Code::PrintScreen);
        assert!(shortcut.mods.is_empty());
    }
}
