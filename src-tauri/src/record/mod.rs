//! Screen recording session management (SPEC §7).
//!
//! The selection overlay asks this module to start a recording; the worker threads live in
//! [`video`] (frames + encoder) and [`audio`] (WASAPI sources). This module owns the
//! session, the output file, notifications, the control bar and the thumbnail hand-off.

pub mod audio;
pub mod bar;
pub mod video;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Local;
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

use crate::capture::geometry::Rect;
use crate::output;
use crate::settings::{self, AudioMode};
use crate::winutil;
use audio::AudioSession;
use video::Target;

/// Filename stem used for every recording (the timestamp tokens come from the template).
const FILENAME_TEMPLATE: &str = "Grabacion_{yyyy}-{MM}-{dd}_{HH}{mm}{ss}";
/// Size of the video toast, matching the capture thumbnail.
const THUMB_WIDTH: u32 = 300;
const THUMB_HEIGHT: u32 = 200;
const THUMB_MARGIN: i32 = 16;

/// Session shared with the commands.
#[derive(Default)]
pub struct RecordingState(Mutex<Option<Active>>);

struct Active {
    path: PathBuf,
    started: Instant,
    pause_started: Option<Instant>,
    paused_accum: Duration,
    paused: Arc<AtomicBool>,
    audio: AudioSession,
    audio_mode: AudioMode,
    fps: u32,
    session: video::Session,
}

impl Active {
    fn elapsed(&self) -> Duration {
        let mut elapsed = self.started.elapsed().saturating_sub(self.paused_accum);
        if let Some(mark) = self.pause_started {
            elapsed = elapsed.saturating_sub(mark.elapsed());
        }
        elapsed
    }
}

/// Payload of the `recording-state` event, mirrored to the toolbar, the bar and the tray.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingInfo {
    pub recording: bool,
    pub paused: bool,
    pub path: Option<String>,
    pub audio: AudioMode,
    pub fps: u32,
    pub elapsed_seconds: u64,
}

impl RecordingInfo {
    fn idle() -> Self {
        Self {
            recording: false,
            paused: false,
            path: None,
            audio: AudioMode::None,
            fps: 30,
            elapsed_seconds: 0,
        }
    }
}

/// Keeps fps values the encoder can honour.
#[must_use]
pub fn normalize_fps(fps: u32) -> u32 {
    if fps >= 55 {
        60
    } else {
        30
    }
}

fn lock<'a>(app: &'a AppHandle) -> Result<std::sync::MutexGuard<'a, Option<Active>>, String> {
    app.state::<RecordingState>()
        .inner()
        .0
        .lock()
        .map_err(|_| "estado de grabación bloqueado".to_string())
}

/// True while a recording is running.
#[must_use]
pub fn is_recording(app: &AppHandle) -> bool {
    lock(app).map(|guard| guard.is_some()).unwrap_or(false)
}

fn snapshot(app: &AppHandle) -> RecordingInfo {
    let Ok(guard) = lock(app) else {
        return RecordingInfo::idle();
    };
    match guard.as_ref() {
        Some(active) => RecordingInfo {
            recording: true,
            paused: active.paused.load(Ordering::Relaxed),
            path: Some(active.path.to_string_lossy().into_owned()),
            audio: active.audio_mode,
            fps: active.fps,
            elapsed_seconds: active.elapsed().as_secs(),
        },
        None => RecordingInfo::idle(),
    }
}

fn publish(app: &AppHandle) {
    let info = snapshot(app);
    if let Err(err) = app.emit("recording-state", &info) {
        eprintln!("[record] no se pudo emitir el estado: {err}");
    }
    crate::tray::set_recording(app, info.recording);
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    if let Err(err) = app.notification().builder().title(title).body(body).show() {
        eprintln!("[record] notificación: {err}");
    }
}

/// Builds the output path inside the configured folder.
fn output_path(settings: &settings::Settings) -> Result<PathBuf, String> {
    let folder = PathBuf::from(&settings.save_folder);
    fs::create_dir_all(&folder)
        .map_err(|err| format!("no se pudo preparar {}: {err}", folder.display()))?;
    let stem = output::render_template(FILENAME_TEMPLATE, &Local::now());
    Ok(output::unique_path(&folder, &stem, "mp4"))
}

/// Starts a recording for `target`.
pub fn start(app: &AppHandle, target: Target, audio_mode: AudioMode, fps: u32) -> Result<(), String> {
    {
        let guard = lock(app)?;
        if guard.is_some() {
            return Err("ya hay una grabación en curso".into());
        }
    }

    let settings = settings::load(app)?;
    let fps = normalize_fps(if fps == 0 { settings.fps } else { fps });
    let path = output_path(&settings)?;

    let (audio, warnings) = AudioSession::start(audio_mode);
    let silent = audio_mode == AudioMode::None || !audio.active;
    let bus = if silent {
        // A silent track keeps the muxer alive; see `RecordFlags::audio`.
        Arc::new(audio::AudioBus::new(1))
    } else {
        Arc::clone(&audio.bus)
    };

    let session = match video::start(target, path.clone(), fps, bus) {
        Ok(session) => session,
        Err(err) => {
            // The encoder may have created an empty file before failing.
            let _ = fs::remove_file(&path);
            return Err(err);
        }
    };

    let paused = Arc::clone(&session.paused);
    let active = Active {
        path: path.clone(),
        started: Instant::now(),
        pause_started: None,
        paused_accum: Duration::ZERO,
        paused,
        audio,
        audio_mode: if silent { AudioMode::None } else { audio_mode },
        fps,
        session,
    };

    {
        let mut guard = lock(app)?;
        *guard = Some(active);
    }

    if let Err(err) = bar::open(app, target, region_of(target)) {
        eprintln!("[record] {err}");
    }

    publish(app);
    if !warnings.is_empty() {
        let message = warnings.join("; ");
        eprintln!("[record] {message}");
        notify(app, "Grabación sin audio", &message);
        let _ = app.emit("recording-warning", &message);
    } else if audio_mode != AudioMode::None && silent {
        notify(
            app,
            "Grabación sin audio",
            "No se encontró ningún dispositivo de audio; la grabación continúa en silencio.",
        );
    }
    Ok(())
}

/// Region covered by the target, in monitor-local coordinates (used to park the bar).
fn region_of(target: Target) -> Rect {
    match target {
        Target::Region { crop, .. } => Rect::new(
            i32::try_from(crop.x).unwrap_or(0),
            i32::try_from(crop.y).unwrap_or(0),
            crop.width,
            crop.height,
        ),
        Target::Monitor { width, height, .. } => Rect::new(0, 0, width, height),
    }
}

/// Starts the recording, or stops it when one is already running.
///
/// Pause/resume belongs to the control bar; the toolbar, tray and hotkey always toggle
/// start/stop so the same key never leaves the app in a paused-but-recording state.
///
/// The work runs on a worker thread: stopping joins the encoder and starting touches
/// WGC/WASAPI, and both used to freeze the event loop (hotkeys included) when they ran
/// on the shortcut/dispatch thread.
pub fn toggle(app: &AppHandle) -> Result<(), String> {
    let handle = app.clone();
    std::thread::spawn(move || {
        let result = if is_recording(&handle) {
            stop(&handle, false)
        } else {
            crate::capture::request(&handle, crate::capture::CaptureMode::Record)
                .map_err(|err| err.to_string())
        };
        if let Err(err) = result {
            eprintln!("[record] {err}");
        }
    });
    Ok(())
}

pub fn pause(app: &AppHandle) -> Result<(), String> {
    {
        let mut guard = lock(app)?;
        let active = guard.as_mut().ok_or_else(|| "no hay ninguna grabación en curso".to_string())?;
        if active.paused.swap(true, Ordering::Relaxed) {
            return Ok(());
        }
        active.pause_started = Some(Instant::now());
        active.audio.set_paused(true);
    }
    publish(app);
    Ok(())
}

pub fn resume(app: &AppHandle) -> Result<(), String> {
    {
        let mut guard = lock(app)?;
        let active = guard.as_mut().ok_or_else(|| "no hay ninguna grabación en curso".to_string())?;
        if !active.paused.swap(false, Ordering::Relaxed) {
            return Ok(());
        }
        if let Some(mark) = active.pause_started.take() {
            active.paused_accum += mark.elapsed();
        }
        active.audio.set_paused(false);
    }
    publish(app);
    Ok(())
}

/// Stops the recording, finalising the file. `delete_file` implements "Cancelar".
pub fn stop(app: &AppHandle, delete_file: bool) -> Result<(), String> {
    let active = {
        let mut guard = lock(app)?;
        guard.take().ok_or_else(|| "no hay ninguna grabación en curso".to_string())?
    };
    // The capture session is free again even if finalising the file fails below.
    crate::capture::release(app);

    bar::close(app);
    let Active { path, session, audio, .. } = active;
    let video::Session { control, paused } = session;

    paused.store(false, Ordering::Relaxed);
    audio.set_paused(false);

    // The callback handle must be cloned before `stop()` consumes the control.
    let callback = control.callback();
    if let Err(err) = control.stop() {
        eprintln!("[record] no se pudo detener la captura: {err}");
    }

    // `windows-capture` uses a parking_lot mutex here, so `lock()` cannot fail.
    let finish = callback.lock().finish();
    drop(audio);

    publish(app);

    if delete_file {
        if let Err(err) = fs::remove_file(&path) {
            eprintln!("[record] no se pudo borrar {}: {err}", path.display());
        }
        return Ok(());
    }

    finish.map_err(|err| format!("no se pudo finalizar el vídeo: {err}"))?;

    let size = fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
    if size == 0 {
        return Err(format!("la grabación quedó vacía: {}", path.display()));
    }

    notify(
        app,
        "Grabación guardada",
        &format!("{} ({:.1} MB)", file_name(&path), size as f64 / 1_048_576.0),
    );
    if let Err(err) = show_video_thumbnail(app, &path) {
        eprintln!("[record] no se pudo mostrar la miniatura: {err}");
    }
    Ok(())
}

/// Stops on application exit without blocking the event loop for long.
pub fn stop_for_exit(app: &AppHandle) {
    if is_recording(app) {
        if let Err(err) = stop(app, false) {
            eprintln!("[record] {err}");
        }
    }
}

#[must_use]
fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn thumbnail_position(app: &AppHandle) -> (i32, i32) {
    let monitors: Vec<Rect> = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|monitor| {
            Rect::new(
                monitor.position().x,
                monitor.position().y,
                monitor.size().width,
                monitor.size().height,
            )
        })
        .collect();
    let index = app
        .cursor_position()
        .ok()
        .and_then(|cursor| {
            crate::capture::geometry::monitor_at(&monitors, cursor.x as i32, cursor.y as i32)
        })
        .unwrap_or(0);
    let rect = monitors
        .get(index)
        .copied()
        .or_else(|| monitors.first().copied())
        .unwrap_or_else(|| Rect::new(0, 0, 1920, 1080));
    crate::capture::geometry::place_bottom_right(rect, (THUMB_WIDTH, THUMB_HEIGHT), THUMB_MARGIN)
}

/// Payload pushed to the thumbnail window when a recording finishes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoPayload {
    pub path: String,
    pub name: String,
}

/// Shows the toast with "Abrir carpeta" / "Reproducir" for a finished recording.
fn show_video_thumbnail(app: &AppHandle, path: &Path) -> Result<(), String> {
    let (x, y) = thumbnail_position(app);
    let window = match app.get_webview_window("thumb") {
        Some(window) => window,
        None => {
            let window = WebviewWindowBuilder::new(app, "thumb", WebviewUrl::App("thumb.html".into()))
                .title("Recortes Pro — miniatura")
                .inner_size(f64::from(THUMB_WIDTH), f64::from(THUMB_HEIGHT))
                .decorations(false)
                .transparent(true)
                .always_on_top(true)
                .skip_taskbar(true)
                .shadow(false)
                .resizable(false)
                .focused(false)
                .visible(false)
                .build()
                .map_err(|err| format!("no se pudo abrir la miniatura: {err}"))?;
            winutil::exclude_from_capture(&window);
            window
        }
    };
    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|err| err.to_string())?;
    window
        .set_size(PhysicalSize::new(THUMB_WIDTH, THUMB_HEIGHT))
        .map_err(|err| err.to_string())?;
    window.show().map_err(|err| err.to_string())?;

    let payload = VideoPayload {
        path: path.to_string_lossy().into_owned(),
        name: file_name(path),
    };
    app.emit_to("thumb", "thumb-video", &payload)
        .map_err(|err| err.to_string())?;

    // The event can race a freshly created webview: repeat it once it has loaded.
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(250));
        if let Err(err) = handle.emit_to("thumb", "thumb-video", &payload) {
            eprintln!("[record] no se pudo repetir el aviso de vídeo: {err}");
        }
    });
    Ok(())
}

/* --- Commands ----------------------------------------------------------- */

#[tauri::command]
pub fn get_recording_state(app: AppHandle) -> RecordingInfo {
    snapshot(&app)
}

#[tauri::command]
pub fn pause_recording(app: AppHandle) -> Result<(), String> {
    pause(&app)
}

#[tauri::command]
pub fn resume_recording(app: AppHandle) -> Result<(), String> {
    resume(&app)
}

#[tauri::command]
pub async fn stop_recording(app: AppHandle) -> Result<(), String> {
    // `finish()` joins the encoder thread; never block the webview command thread on it.
    tauri::async_runtime::spawn_blocking(move || stop(&app, false))
        .await
        .map_err(|err| format!("no se pudo detener la grabación: {err}"))?
}

#[tauri::command]
pub async fn cancel_recording(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || stop(&app, true))
        .await
        .map_err(|err| format!("no se pudo cancelar la grabación: {err}"))?
}

/// Opens a finished recording with the default player.
#[tauri::command]
pub fn play_recording(app: AppHandle, path: String) -> Result<(), String> {
    ensure_file(&path)?;
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|err| err.to_string())
}

/// Reveals a finished recording in Explorer.
#[tauri::command]
pub fn reveal_recording(app: AppHandle, path: String) -> Result<(), String> {
    ensure_file(&path)?;
    app.opener()
        .reveal_item_in_dir(Path::new(&path))
        .map_err(|err| err.to_string())
}

fn ensure_file(path: &str) -> Result<(), String> {
    if Path::new(path).is_file() {
        Ok(())
    } else {
        Err(format!("el archivo ya no existe: {path}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fps_values_are_normalised() {
        assert_eq!(normalize_fps(0), 30);
        assert_eq!(normalize_fps(24), 30);
        assert_eq!(normalize_fps(55), 60);
        assert_eq!(normalize_fps(120), 60);
    }

    #[test]
    fn monitoring_targets_cover_their_region() {
        let target = Target::Monitor { index: 1, width: 1920, height: 1080 };
        assert_eq!(region_of(target), Rect::new(0, 0, 1920, 1080));

        let target = Target::Region {
            index: 0,
            width: 1920,
            height: 1080,
            crop: video::Crop { x: 100, y: 50, width: 640, height: 480 },
        };
        assert_eq!(region_of(target), Rect::new(100, 50, 640, 480));
    }

    #[test]
    fn idle_info_is_not_recording() {
        let info = RecordingInfo::idle();
        assert!(!info.recording);
        assert!(!info.paused);
        assert!(info.path.is_none());
    }
}
