//! guiño — application shell.
//!
//! Batch 2 wiring: region/window/fullscreen still captures, the freeze-frame overlay
//! and the clipboard + autosave + thumbnail output pipeline.

mod actions;
mod annotate;
mod browser;
mod capture;
mod deeplink;
mod handoff;
mod ocr;
mod output;
mod record;
mod settings;
mod shortcuts;
mod tray;
mod winutil;

use std::time::Instant;

use tauri::{AppHandle, Manager};
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_global_shortcut::ShortcutState;

/// Enables or disables launch-at-login to match the persisted setting.
pub fn apply_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;

    let manager = app.autolaunch();
    let current = manager.is_enabled().map_err(|err| err.to_string())?;
    if current == enabled {
        return Ok(());
    }
    if enabled {
        manager.enable()
    } else {
        manager.disable()
    }
    .map_err(|err| err.to_string())
}

/// Parses and dispatches a `guino://` (or legacy `recortes://`) URL, logging every failure.
///
/// The de-duplication lives here because the same URL can be announced twice (deep-link
/// plugin init plus single-instance forwarding); one gesture must only run once.
pub fn handle_deeplink(app: &AppHandle, raw: &str) {
    if !app
        .state::<deeplink::DedupeGuard>()
        .should_dispatch(raw, Instant::now())
    {
        eprintln!("[deeplink] duplicado ignorado: {raw:?}");
        return;
    }
    match deeplink::parse_deeplink(raw) {
        Ok(action) => {
            if let Err(err) = actions::dispatch(app, action) {
                eprintln!("[deeplink] no se pudo ejecutar {action:?}: {err}");
            }
        }
        Err(err) => eprintln!("[deeplink] enlace inválido {raw:?}: {err}"),
    }
}

/// True when `argv` carries a deep link; the plugin already forwarded it to `on_open_url`.
fn carries_deeplink(argv: &[String]) -> bool {
    argv.iter().skip(1).any(|arg| deeplink::has_scheme(arg))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        // Single instance must be the first plugin: it owns argv forwarding.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // With the `deep-link` feature the plugin already handed these arguments to
            // tauri-plugin-deep-link, which emits them through `on_open_url`. Dispatching
            // them again here is what ran every deep link twice (two PNGs per link).
            if !carries_deeplink(&argv) {
                let _ = actions::show_toolbar(app);
            }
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
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .manage(shortcuts::HotkeyState::default())
        .manage(capture::CaptureState::default())
        .manage(output::OutputState::default())
        .manage(handoff::HandoffState::default())
        .manage(record::RecordingState::default())
        .manage(actions::WelcomeState::default())
        .manage(deeplink::DedupeGuard::default())
        .invoke_handler(tauri::generate_handler![
            settings::get_settings,
            settings::save_settings,
            actions::run_action,
            actions::hide_toolbar_cmd,
            actions::toggle_toolbar_cmd,
            actions::quit_app,
            actions::open_welcome_cmd,
            actions::welcome_take_step,
            browser::list_browsers,
            browser::install_extension,
            browser::set_protocol_policy,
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
            tray::create(&handle)?;

            #[cfg(desktop)]
            for scheme in [deeplink::SCHEME, deeplink::LEGACY_SCHEME] {
                if let Err(err) = app.deep_link().register(scheme) {
                    eprintln!("[deeplink] no se pudo registrar el esquema {scheme}: {err}");
                }
            }

            // Listen before reading the pending URL: a forwarded link from a second instance
            // arrives as an event, while the link in this process' argv was emitted during
            // plugin init (before any listener existed) and only survives in `get_current`.
            let dl_handle = handle.clone();
            app.deep_link().on_open_url(move |event| {
                for url in event.urls() {
                    handle_deeplink(&dl_handle, url.as_str());
                }
            });
            let cold_start = app
                .deep_link()
                .get_current()
                .ok()
                .flatten()
                .unwrap_or_default();

            // A deep link that started the app must not flash the toolbar first.
            if cold_start.is_empty() {
                actions::show_toolbar(&handle)?;
            } else {
                for url in &cold_start {
                    handle_deeplink(&handle, url.as_str());
                }
            }
            // First launch: the wizard explains the hotkey and the browser launcher.
            if !current.first_run_done {
                if let Err(err) = actions::open_welcome(&handle, Some(1)) {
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
