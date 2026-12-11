//! Still capture orchestration: freeze-frame sessions, overlay lifecycle and crop commands.
//!
//! Flow for region/window: capture every monitor → keep the frames in [`CaptureState`] →
//! open one transparent overlay per monitor → the page asks for its frame → the user
//! confirms → the crop is handed to [`crate::output`] on a worker thread.

pub mod geometry;
pub mod region;
pub mod screen;
pub mod window;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use image::ImageEncoder;
use serde::{Deserialize, Serialize};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager};

use crate::output;
use crate::record::video::{clip_crop, Crop, Target};
use crate::settings::AudioMode;
use geometry::Rect;
use screen::MonitorInfo;
use window::WindowInfo;

/// How long the desktop gets to repaint after hiding the toolbar.
const DWM_SETTLE: Duration = Duration::from_millis(120);

/// What the user asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaptureMode {
    Region,
    Window,
    Fullscreen,
    /// Selection used to start a screen recording (region, window or monitor).
    Record,
}

/// What to do with the finished crop. The overlay mini-toolbar can override settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaptureIntent {
    /// Save always; copy when the setting allows it.
    Both,
    /// Copy without saving.
    Copy,
    /// Save without copying.
    Save,
}

impl CaptureIntent {
    #[must_use]
    pub const fn saves(self) -> bool {
        !matches!(self, Self::Copy)
    }

    #[must_use]
    pub const fn copies(self, setting: bool) -> bool {
        match self {
            Self::Both => setting,
            Self::Copy => true,
            Self::Save => false,
        }
    }
}

/// Extra window the user asked for from the overlay mini-toolbar (SPEC §4–§6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PostAction {
    Edit,
    Pin,
    Ocr,
}

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("no se encontró ningún monitor")]
    NoMonitors,
    #[error("el monitor {0} no forma parte de la captura")]
    UnknownMonitor(u32),
    #[error("la selección está vacía")]
    EmptySelection,
    #[error("no hay ninguna captura en curso")]
    NoSession,
    #[error("estado de captura bloqueado")]
    Poisoned,
    #[error("no se pudo abrir la ventana de selección: {0}")]
    Overlay(String),
    #[error("error de captura de pantalla: {0}")]
    Screen(#[from] xcap::XCapError),
    #[error("error del sistema: {0}")]
    System(String),
    #[error(transparent)]
    Output(#[from] output::OutputError),
}

/// In-flight freeze-frame session shared with the overlay commands.
#[derive(Default)]
pub struct CaptureState {
    inner: Mutex<Option<Session>>,
    delay_seconds: AtomicU64,
}

struct Session {
    mode: CaptureMode,
    monitors: Vec<MonitorInfo>,
    frames: BTreeMap<u32, image::RgbaImage>,
    windows: Vec<WindowInfo>,
}

/// Payload the overlay page needs before it can draw anything.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayInfo {
    pub mode: CaptureMode,
    pub index: u32,
    pub monitor: MonitorInfo,
    pub frame_width: u32,
    pub frame_height: u32,
    pub monitors: Vec<MonitorInfo>,
    /// Absolute physical rects, front-most first (window mode only).
    pub windows: Vec<WindowInfo>,
}

impl CaptureState {
    #[must_use]
    pub fn delay_seconds(&self) -> u64 {
        self.delay_seconds.load(Ordering::Relaxed)
    }

    fn set_delay_seconds(&self, seconds: u64) {
        self.delay_seconds.store(seconds.min(60), Ordering::Relaxed);
    }

    fn replace(&self, session: Option<Session>) -> Result<(), CaptureError> {
        let mut guard = self.inner.lock().map_err(|_| CaptureError::Poisoned)?;
        *guard = session;
        Ok(())
    }

    fn with<T>(&self, f: impl FnOnce(&Session) -> Result<T, CaptureError>) -> Result<T, CaptureError> {
        let guard = self.inner.lock().map_err(|_| CaptureError::Poisoned)?;
        let session = guard.as_ref().ok_or(CaptureError::NoSession)?;
        f(session)
    }
}

/// Entry point used by toolbar, tray, hotkeys and deep links.
///
/// The delay is honoured here so every trigger behaves the same: the toolbar shows a
/// countdown badge (via `capture-countdown`) and the capture runs on a worker thread.
pub fn request(app: &AppHandle, mode: CaptureMode) -> Result<(), CaptureError> {
    let delay = app.state::<CaptureState>().delay_seconds();
    if delay > 0 {
        if let Err(err) = crate::actions::show_toolbar(app) {
            eprintln!("[capture] no se pudo mostrar la barra para la cuenta atrás: {err}");
        }
        app.emit("capture-countdown", delay)
            .map_err(|err| CaptureError::System(err.to_string()))?;
    }

    let handle = app.clone();
    std::thread::spawn(move || {
        if delay > 0 {
            std::thread::sleep(Duration::from_secs(delay));
        }
        if let Err(err) = run(&handle, mode) {
            eprintln!("[capture] {err}");
            let _ = handle.emit("capture-failed", err.to_string());
        }
    });
    Ok(())
}

fn run(app: &AppHandle, mode: CaptureMode) -> Result<(), CaptureError> {
    // A second trigger while the overlays are open restarts cleanly.
    region::close_all(app);
    app.state::<CaptureState>().replace(None)?;

    if let Err(err) = crate::actions::hide_toolbar(app) {
        eprintln!("[capture] no se pudo ocultar la barra: {err}");
    }
    std::thread::sleep(DWM_SETTLE);

    match mode {
        CaptureMode::Fullscreen => fullscreen(app),
        CaptureMode::Region | CaptureMode::Window | CaptureMode::Record => begin_selection(app, mode),
    }
}

fn fullscreen(app: &AppHandle) -> Result<(), CaptureError> {
    let settings = crate::settings::load(app).map_err(CaptureError::System)?;
    let frames = screen::capture_all()?;

    let (image, origin) = if settings.fullscreen_all_monitors {
        (screen::stitch(&frames)?, None)
    } else {
        let cursor = app.cursor_position().ok().map(|pos| (pos.x as i32, pos.y as i32));
        let frame = screen::frame_at(&frames, cursor).ok_or(CaptureError::NoMonitors)?;
        (frame.image.clone(), Some(frame.info.rect))
    };

    let record = output::deliver(app, image, CaptureIntent::Both, origin)?;
    if record.path.is_none() && !record.copied {
        eprintln!("[capture] la captura de pantalla completa no se guardó ni se copió");
    }
    Ok(())
}

fn begin_selection(app: &AppHandle, mode: CaptureMode) -> Result<(), CaptureError> {
    let frames = screen::capture_all()?;
    let monitors: Vec<MonitorInfo> = frames.iter().map(|frame| frame.info.clone()).collect();
    // Record mode also lets the user click a window, so it needs the window list too.
    let windows = if mode == CaptureMode::Region { Vec::new() } else { window::list_visible() };

    let mut by_monitor = BTreeMap::new();
    for frame in frames {
        by_monitor.insert(frame.info.index, frame.image);
    }

    app.state::<CaptureState>()
        .replace(Some(Session { mode, monitors: monitors.clone(), frames: by_monitor, windows }))?;

    if let Err(err) = region::open(app, &monitors) {
        let _ = app.state::<CaptureState>().replace(None);
        return Err(err);
    }
    Ok(())
}

fn close_overlays_and_clear(app: &AppHandle) -> Result<(), String> {
    region::close_all(app);
    app.state::<CaptureState>().replace(None).map_err(|err| err.to_string())
}

fn hand_to_output(
    app: &AppHandle,
    image: image::RgbaImage,
    intent: CaptureIntent,
    origin: Option<Rect>,
    post: Option<PostAction>,
) {
    let handle = app.clone();
    std::thread::spawn(move || match output::deliver(&handle, image, intent, origin) {
        Ok(record) => {
            if let Some(action) = post {
                if let Err(err) = crate::annotate::dispatch(&handle, action, record.id) {
                    eprintln!("[capture] no se pudo abrir la acción {action:?}: {err}");
                    let _ = handle.emit("capture-failed", err);
                }
            }
        }
        Err(err) => {
            eprintln!("[output] {err}");
            let _ = handle.emit("capture-failed", err.to_string());
        }
    });
}

#[tauri::command]
pub fn overlay_ready(app: AppHandle, index: u32) -> Result<(), String> {
    region::show(&app, index).map_err(|err| err.to_string())?;

    // Only the overlay under the cursor takes keyboard focus: arrow keys must move the
    // selection the user is looking at, not whichever page finished painting last.
    let cursor = app.cursor_position().ok();
    let cursor_monitor = app
        .state::<CaptureState>()
        .with(|session| {
            let rects: Vec<Rect> = session.monitors.iter().map(|monitor| monitor.rect).collect();
            Ok(cursor.and_then(|position| {
                geometry::monitor_at(&rects, position.x as i32, position.y as i32)
            }))
        })
        .ok()
        .flatten();
    let focus = cursor_monitor.is_none_or(|target| target == index as usize);

    if focus {
        region::focus(&app, index).map_err(|err| err.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn get_overlay_info(app: AppHandle, index: u32) -> Result<OverlayInfo, String> {
    app.state::<CaptureState>()
        .with(|session| {
            let monitor = session
                .monitors
                .iter()
                .find(|monitor| monitor.index == index)
                .cloned()
                .ok_or(CaptureError::UnknownMonitor(index))?;
            let frame = session.frames.get(&index).ok_or(CaptureError::UnknownMonitor(index))?;
            Ok(OverlayInfo {
                mode: session.mode,
                index,
                frame_width: frame.width(),
                frame_height: frame.height(),
                monitor,
                monitors: session.monitors.clone(),
                windows: session.windows.clone(),
            })
        })
        .map_err(|err| err.to_string())
}

/// Serves the frozen frame as raw PNG bytes (no base64 round-trip).
#[tauri::command]
pub fn get_overlay_frame(app: AppHandle, index: u32) -> Result<Response, String> {
    let bytes = app
        .state::<CaptureState>()
        .with(|session| {
            let frame = session.frames.get(&index).ok_or(CaptureError::UnknownMonitor(index))?;
            let mut buffer = Vec::new();
            image::codecs::png::PngEncoder::new(&mut buffer)
                .write_image(frame.as_raw(), frame.width(), frame.height(), image::ExtendedColorType::Rgba8)
                .map_err(|err| CaptureError::System(err.to_string()))?;
            Ok(buffer)
        })
        .map_err(|err| err.to_string())?;
    Ok(Response::new(bytes))
}

#[tauri::command]
// The IPC signature mirrors the frontend call; grouping it would only move the noise.
#[allow(clippy::too_many_arguments)]
pub fn finish_region(
    app: AppHandle,
    index: u32,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    intent: CaptureIntent,
    post: Option<PostAction>,
) -> Result<(), String> {
    let (cropped, origin) = app
        .state::<CaptureState>()
        .with(|session| {
            let monitor = session
                .monitors
                .iter()
                .find(|monitor| monitor.index == index)
                .ok_or(CaptureError::UnknownMonitor(index))?;
            let frame = session.frames.get(&index).ok_or(CaptureError::UnknownMonitor(index))?;
            let cropped = geometry::crop_frame(frame, Rect::new(x, y, width, height))
                .ok_or(CaptureError::EmptySelection)?;
            let origin = Rect::new(monitor.rect.x + x, monitor.rect.y + y, cropped.width(), cropped.height());
            Ok((cropped, origin))
        })
        .map_err(|err| err.to_string())?;

    close_overlays_and_clear(&app)?;
    hand_to_output(&app, cropped, intent, Some(origin), post);
    Ok(())
}

#[tauri::command]
pub fn finish_window(app: AppHandle, index: u32, x: i32, y: i32) -> Result<(), String> {
    let (target, cropped) = app
        .state::<CaptureState>()
        .with(|session| {
            let monitor = session
                .monitors
                .iter()
                .find(|monitor| monitor.index == index)
                .ok_or(CaptureError::UnknownMonitor(index))?;
            let absolute_x = monitor.rect.x + x;
            let absolute_y = monitor.rect.y + y;
            let target = window::hit_test(&session.windows, absolute_x, absolute_y)
                .ok_or_else(|| CaptureError::System("no hay ninguna ventana en ese punto".into()))?
                .rect;

            let crops: Vec<(Rect, &image::RgbaImage)> = session
                .frames
                .iter()
                .filter_map(|(frame_index, image)| {
                    let monitor = session.monitors.iter().find(|m| m.index == *frame_index)?;
                    Some((monitor.rect, image))
                })
                .collect();

            let cropped = window::compose(&crops, target).ok_or(CaptureError::EmptySelection)?;
            Ok((target, cropped))
        })
        .map_err(|err| err.to_string())?;

    eprintln!(
        "[capture] ventana capturada ({}x{} en {}, {})",
        target.width, target.height, target.x, target.y
    );
    close_overlays_and_clear(&app)?;
    hand_to_output(&app, cropped, CaptureIntent::Both, Some(target), None);
    Ok(())
}

#[tauri::command]
pub fn cancel_region(app: AppHandle) -> Result<(), String> {
    close_overlays_and_clear(&app)
}

/* --- Recording selection (batch 4) -------------------------------------- */

/// Region chosen in record mode: records that monitor region.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn finish_record_region(
    app: AppHandle,
    index: u32,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    audio: AudioMode,
    fps: u32,
) -> Result<(), String> {
    let target = app
        .state::<CaptureState>()
        .with(|session| {
            let monitor = session
                .monitors
                .iter()
                .find(|monitor| monitor.index == index)
                .ok_or(CaptureError::UnknownMonitor(index))?;
            let frame = Rect::new(0, 0, monitor.rect.width, monitor.rect.height);
            let clipped = geometry::intersect(
                Rect::new(x, y, width.max(1), height.max(1)),
                frame,
            )
            .ok_or(CaptureError::EmptySelection)?;
            Ok(Target::Region {
                index,
                width: monitor.rect.width,
                height: monitor.rect.height,
                crop: clip_crop(
                    (monitor.rect.width, monitor.rect.height),
                    Crop {
                        x: u32::try_from(clipped.x).unwrap_or(0),
                        y: u32::try_from(clipped.y).unwrap_or(0),
                        width: clipped.width,
                        height: clipped.height,
                    },
                ),
            })
        })
        .map_err(|err| err.to_string())?;

    close_overlays_and_clear(&app)?;
    crate::record::start(&app, target, audio, fps)
}

/// Window clicked in record mode: records the part of it inside the clicked monitor.
#[tauri::command]
pub fn finish_record_window(
    app: AppHandle,
    index: u32,
    x: i32,
    y: i32,
    audio: AudioMode,
    fps: u32,
) -> Result<(), String> {
    let target = app
        .state::<CaptureState>()
        .with(|session| {
            let monitor = session
                .monitors
                .iter()
                .find(|monitor| monitor.index == index)
                .ok_or(CaptureError::UnknownMonitor(index))?;
            let window_rect = window::hit_test(
                &session.windows,
                monitor.rect.x + x,
                monitor.rect.y + y,
            )
            .ok_or_else(|| CaptureError::System("no hay ninguna ventana en ese punto".into()))?
            .rect;
            let overlap = geometry::intersect(window_rect, monitor.rect)
                .ok_or(CaptureError::EmptySelection)?;
            Ok(Target::Region {
                index,
                width: monitor.rect.width,
                height: monitor.rect.height,
                crop: clip_crop(
                    (monitor.rect.width, monitor.rect.height),
                    Crop {
                        x: u32::try_from(overlap.x - monitor.rect.x).unwrap_or(0),
                        y: u32::try_from(overlap.y - monitor.rect.y).unwrap_or(0),
                        width: overlap.width,
                        height: overlap.height,
                    },
                ),
            })
        })
        .map_err(|err| err.to_string())?;

    close_overlays_and_clear(&app)?;
    crate::record::start(&app, target, audio, fps)
}

/// `F` in the record overlay: records the whole monitor.
#[tauri::command]
pub fn finish_record_fullscreen(
    app: AppHandle,
    index: u32,
    audio: AudioMode,
    fps: u32,
) -> Result<(), String> {
    let target = app
        .state::<CaptureState>()
        .with(|session| {
            let monitor = session
                .monitors
                .iter()
                .find(|monitor| monitor.index == index)
                .ok_or(CaptureError::UnknownMonitor(index))?;
            Ok(Target::Monitor {
                index,
                width: monitor.rect.width,
                height: monitor.rect.height,
            })
        })
        .map_err(|err| err.to_string())?;

    close_overlays_and_clear(&app)?;
    crate::record::start(&app, target, audio, fps)
}

/// Esc in the record overlay: no recording, just close.
#[tauri::command]
pub fn cancel_record_selection(app: AppHandle) -> Result<(), String> {
    close_overlays_and_clear(&app)
}

#[tauri::command]
pub fn set_capture_delay(app: AppHandle, seconds: u64) {
    app.state::<CaptureState>().set_delay_seconds(seconds);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intent_flags_follow_the_requested_action() {
        assert!(CaptureIntent::Both.saves());
        assert!(CaptureIntent::Both.copies(true));
        assert!(!CaptureIntent::Both.copies(false));
        assert!(!CaptureIntent::Copy.saves());
        assert!(CaptureIntent::Copy.copies(false));
        assert!(CaptureIntent::Save.saves());
        assert!(!CaptureIntent::Save.copies(true));
    }

    #[test]
    fn intent_deserialises_from_camel_case() {
        let both: CaptureIntent = serde_json::from_str("\"both\"").expect("both");
        let copy: CaptureIntent = serde_json::from_str("\"copy\"").expect("copy");
        assert_eq!(both, CaptureIntent::Both);
        assert_eq!(copy, CaptureIntent::Copy);
    }
}
