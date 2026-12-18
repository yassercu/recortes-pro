//! guiño — application shell.
//!
//! Batch 2 wiring: region/window/fullscreen still captures, the freeze-frame overlay
//! and the clipboard + autosave + thumbnail output pipeline.

mod actions;
mod annotate;
mod capture;
mod handoff;
mod ocr;
mod output;
mod record;
mod settings;
mod shortcuts;
mod snipping_key;
mod tray;
mod updater;
mod winutil;

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::ShortcutState;

/// What the Run entry must become for the persisted `autostart` flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutostartChange {
    Register,
    Remove,
    Keep,
}

/// Enabling always registers again: the plugin's `enable()` rewrites the Run value with the
/// path of the running exe, so the entry follows the copy the user actually launches. The
/// plugin's `is_enabled()` only reports that a value exists, so it cannot detect a stale path.
/// Disabling removes the entry only when one is present.
fn autostart_change(enabled: bool, registered: bool) -> AutostartChange {
    match (enabled, registered) {
        (true, _) => AutostartChange::Register,
        (false, true) => AutostartChange::Remove,
        (false, false) => AutostartChange::Keep,
    }
}

/// Enables or disables launch-at-login to match the persisted setting.
pub fn apply_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;

    let manager = app.autolaunch();
    let registered = manager.is_enabled().map_err(|err| err.to_string())?;
    match autostart_change(enabled, registered) {
        AutostartChange::Register => manager.enable(),
        AutostartChange::Remove => manager.disable(),
        AutostartChange::Keep => Ok(()),
    }
    .map_err(|err| err.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        // Single instance must be the first plugin: it owns argv forwarding.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            // A second launch only asks the running instance to show its toolbar.
            let _ = actions::show_toolbar(app);
        }))
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        if let Some(action) = shortcuts::lookup(app, shortcut) {
                            if let Err(err) = actions::dispatch(app, action) {
                                eprintln!("[shortcuts] {err}");
                            }
                        }
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(shortcuts::HotkeyState::default())
        .manage(updater::PendingUpdate::default())
        .manage(snipping_key::SnippingKeyState::default())
        .manage(capture::CaptureState::default())
        .manage(output::OutputState::default())
        .manage(handoff::HandoffState::default())
        .manage(record::RecordingState::default())
        .invoke_handler(tauri::generate_handler![
            settings::get_settings,
            settings::save_settings,
            shortcuts::get_print_screen_warning,
            actions::run_action,
            actions::hide_toolbar_cmd,
            actions::toggle_toolbar_cmd,
            actions::quit_app,
            actions::open_about_cmd,
            capture::overlay_ready,
            capture::get_overlay_info,
            capture::get_overlay_frame,
            capture::finish_region,
            capture::finish_region_edited,
            capture::finish_window,
            capture::cancel_region,
            capture::set_capture_delay,
            capture::finish_record_region,
            capture::finish_record_window,
            capture::finish_record_fullscreen,
            capture::cancel_record_selection,
            record::get_recording_state,
            record::pause_recording,
            record::resume_recording,
            record::stop_recording,
            record::cancel_recording,
            record::play_recording,
            record::reveal_recording,
            output::get_last_capture,
            output::get_thumb_preview,
            output::copy_last_capture,
            output::open_capture_folder,
            output::copy_text,
            output::get_capture_path,
            annotate::get_capture_png,
            annotate::open_editor,
            annotate::open_pin,
            annotate::copy_capture,
            annotate::save_capture,
            annotate::register_edited,
            annotate::save_edited,
            ocr::run_ocr,
            updater::check_update,
            updater::install_update,
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            let current = settings::load(&handle)?;
            if let Err(err) = apply_autostart(&handle, current.autostart) {
                eprintln!("[autostart] {err}");
            }
            if let Err(err) = shortcuts::register_all(&handle, &current) {
                eprintln!("[shortcuts] {err}");
            }
            if let Err(err) = snipping_key::apply(&handle, &current) {
                eprintln!("[snipping-key] {err}");
            }
            tray::create(&handle)?;
            // Never blocks the shell: it checks GitHub at most once a day and only labels
            // the tray when there is something to install.
            updater::spawn_startup_check(&handle);

            // The app starts in the background: the tray icon is the only UI. The toolbar is
            // shown on demand (main hotkey, tray click or a second launch).
            // First launch is the one exception: the wizard explains the hotkey and the tray,
            // then closes and leaves the app in the tray.
            if !current.first_run_done {
                if let Err(err) = actions::open_welcome(&handle) {
                    eprintln!("[welcome] {err}");
                }
            }
            // The toolbar must not appear inside its own recordings.
            if let Some(window) = handle.get_webview_window("main") {
                winutil::exclude_from_capture(&window);
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error al iniciar guiño");

    app.run(|handle, event| {
        // Finalising an MP4 joins the encoder thread: keep the event loop answering while
        // the recording is closed, then exit (a second exit request finds no recording).
        if let tauri::RunEvent::ExitRequested { api, .. } = event {
            if record::is_recording(handle) {
                api.prevent_exit();
                let handle = handle.clone();
                std::thread::spawn(move || {
                    record::stop_for_exit(&handle);
                    handle.exit(0);
                });
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enabled_autostart_always_rewrites_the_entry() {
        // Covers a stale portable path: the entry exists, but must be rewritten anyway.
        assert_eq!(autostart_change(true, true), AutostartChange::Register);
        assert_eq!(autostart_change(true, false), AutostartChange::Register);
    }

    #[test]
    fn disabled_autostart_removes_only_an_existing_entry() {
        assert_eq!(autostart_change(false, true), AutostartChange::Remove);
        assert_eq!(autostart_change(false, false), AutostartChange::Keep);
    }
}
