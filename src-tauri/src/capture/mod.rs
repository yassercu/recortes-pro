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
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use image::ImageEncoder;
use serde::{Deserialize, Serialize};
use tauri::ipc::{InvokeBody, Request, Response};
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
    /// Neither saves nor copies: the image only feeds the requested post action
    /// (editor, pin or OCR), which is opened without touching the disk.
    Handoff,
}

impl CaptureIntent {
    #[must_use]
    pub const fn saves(self) -> bool {
        matches!(self, Self::Both | Self::Save)
    }

    #[must_use]
    pub const fn copies(self, setting: bool) -> bool {
        match self {
            Self::Both => setting,
            Self::Copy => true,
            Self::Save | Self::Handoff => false,
        }
    }

    /// Parses the wire name carried in the raw-body IPC headers.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "both" => Ok(Self::Both),
            "copy" => Ok(Self::Copy),
            "save" => Ok(Self::Save),
            "handoff" => Ok(Self::Handoff),
            other => Err(format!("intención de captura desconocida: {other}")),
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

impl PostAction {
    /// Parses the wire name carried in the raw-body IPC headers.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "edit" => Ok(Self::Edit),
            "pin" => Ok(Self::Pin),
            "ocr" => Ok(Self::Ocr),
            other => Err(format!("acción posterior desconocida: {other}")),
        }
    }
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
    #[error("ya hay una captura en curso")]
    Busy,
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

/// Lifecycle of a capture session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    /// Nothing in flight: a new capture may start.
    #[default]
    Idle,
    /// Overlays are open for a still capture or for a recording selection.
    Selecting,
    /// A recording is running, started by an explicit confirmation of the selection.
    Recording,
    /// Overlays are being destroyed; a new capture must wait until they are gone.
    Closing,
}

/// Pure transition table for [`CaptureState`].
///
/// Guards every dispatch: a second trigger while the overlay is open must neither tear the
/// session down nor start anything, and Escape only ever returns to [`Phase::Idle`].
#[derive(Debug, Default)]
pub struct SessionMachine {
    phase: Phase,
}

impl SessionMachine {
    #[must_use]
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Accepts a new capture request. `false` when a session is already in flight.
    pub fn begin_selection(&mut self) -> bool {
        if self.phase != Phase::Idle {
            return false;
        }
        self.phase = Phase::Selecting;
        true
    }

    /// Marks the overlays as being torn down; only meaningful during a selection.
    pub fn begin_closing(&mut self) {
        if self.phase == Phase::Selecting {
            self.phase = Phase::Closing;
        }
    }

    /// The overlays are gone: a finished still capture is idle again.
    pub fn settle(&mut self) {
        if self.phase == Phase::Closing {
            self.phase = Phase::Idle;
        }
    }

    /// Recording starts only from an explicit confirmation of the open selection.
    pub fn begin_recording(&mut self) -> bool {
        if self.phase != Phase::Selecting {
            return false;
        }
        self.phase = Phase::Recording;
        true
    }

    /// Escape, cancel and every failure path return to idle; nothing starts recording.
    pub fn cancel(&mut self) {
        self.phase = Phase::Idle;
    }
}

/// In-flight freeze-frame session shared with the overlay commands.
#[derive(Default)]
pub struct CaptureState {
    inner: Mutex<Option<Session>>,
    machine: Mutex<SessionMachine>,
    toolbar_was_visible: AtomicBool,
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

    #[must_use]
    pub fn phase(&self) -> Phase {
        self.machine
            .lock()
            .map_or(Phase::Idle, |machine| machine.phase())
    }

    fn with_machine(&self, update: impl FnOnce(&mut SessionMachine) -> bool) -> bool {
        self.machine
            .lock()
            .is_ok_and(|mut machine| update(&mut machine))
    }

    /// Reserves the session for a new capture. `false` when one is already in flight.
    fn begin_selection(&self) -> bool {
        self.with_machine(SessionMachine::begin_selection)
    }

    fn begin_recording(&self) -> bool {
        self.with_machine(SessionMachine::begin_recording)
    }

    fn begin_closing(&self) {
        let _ = self.machine.lock().map(|mut machine| machine.begin_closing());
    }

    fn settle(&self) {
        let _ = self.machine.lock().map(|mut machine| machine.settle());
    }

    fn reset_phase(&self) {
        let _ = self.machine.lock().map(|mut machine| machine.cancel());
    }

    /// Remembers whether this capture hid the toolbar so failures can bring it back.
    fn remember_toolbar(&self, visible: bool) {
        self.toolbar_was_visible.store(visible, Ordering::Relaxed);
    }

    fn restore_toolbar(&self, app: &AppHandle) {
        if self.toolbar_was_visible.swap(false, Ordering::Relaxed) {
            if let Err(err) = crate::actions::show_toolbar(app) {
                eprintln!("[capture] no se pudo restaurar la barra: {err}");
            }
        }
    }

    /// Aborts the in-flight session (any phase) and restores the toolbar when we hid it.
    fn fail(&self, app: &AppHandle) {
        self.reset_phase();
        self.restore_toolbar(app);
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
    let state = app.state::<CaptureState>();
    if !state.begin_selection() {
        // A repeat while the overlay is open must not restart the session (it used to close
        // the live overlay and then fail to reopen it). Bring the selection forward instead.
        if state.phase() == Phase::Selecting {
            region::focus_any(app);
            return Ok(());
        }
        return Err(CaptureError::Busy);
    }

    let delay = state.delay_seconds();
    if delay > 0 {
        if let Err(err) = crate::actions::show_toolbar(app) {
            eprintln!("[capture] no se pudo mostrar la barra para la cuenta atrás: {err}");
        }
        if let Err(err) = app.emit("capture-countdown", delay) {
            state.fail(app);
            return Err(CaptureError::System(err.to_string()));
        }
    }

    let handle = app.clone();
    std::thread::spawn(move || {
        if delay > 0 {
            std::thread::sleep(Duration::from_secs(delay));
        }
        if let Err(err) = run(&handle, mode) {
            eprintln!("[capture] {err}");
            let _ = handle.emit("capture-failed", err.to_string());
            // B4: a failed capture must never leave the toolbar hidden.
            handle.state::<CaptureState>().fail(&handle);
        }
    });
    Ok(())
}

fn run(app: &AppHandle, mode: CaptureMode) -> Result<(), CaptureError> {
    let state = app.state::<CaptureState>();
    state.remember_toolbar(crate::actions::toolbar_visible(app));

    // A previous session's overlays may still be alive; close them before capturing.
    region::close_all(app);
    state.replace(None)?;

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
    // A fullscreen capture has no overlay to close, so it is idle as soon as it is delivered.
    app.state::<CaptureState>().reset_phase();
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
    let state = app.state::<CaptureState>();
    state.begin_closing();
    region::close_all(app);
    state.replace(None).map_err(|err| err.to_string())?;
    wait_for_overlays_closed(app);
    Ok(())
}

/// Overlay windows are destroyed asynchronously: reopening one immediately reuses a label
/// whose webview still exists ("a webview with label `overlay-0` already exists").
///
/// The session stays in [`Phase::Closing`] until every overlay is gone (or a timeout fires),
/// so any trigger arriving meanwhile is ignored instead of being lost.
fn wait_for_overlays_closed(app: &AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline && region::any_open(&handle) {
            std::thread::sleep(Duration::from_millis(15));
        }
        if let Some(state) = handle.try_state::<CaptureState>() {
            state.settle();
        }
    });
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
            // A crop that could not be written is a failed capture: bring the bar back.
            handle.state::<CaptureState>().fail(&handle);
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
            image::codecs::png::PngEncoder::new_with_quality(
                &mut buffer,
                image::codecs::png::CompressionType::Fast,
                image::codecs::png::FilterType::NoFilter,
            )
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

/// Parses the `x,y,width,height` rect carried in a raw-body IPC header.
fn parse_rect_header(value: &str) -> Result<Rect, String> {
    let parts: Vec<&str> = value.split(',').map(str::trim).collect();
    if parts.len() != 4 {
        return Err("la selección recibida no es válida".to_string());
    }
    let number = |index: usize| {
        parts
            .get(index)
            .and_then(|part| part.parse::<i32>().ok())
            .ok_or_else(|| "la selección recibida no es válida".to_string())
    };
    let width = u32::try_from(number(2)?)
        .ok()
        .filter(|width| *width > 0)
        .ok_or_else(|| "la selección recibida no es válida".to_string())?;
    let height = u32::try_from(number(3)?)
        .ok()
        .filter(|height| *height > 0)
        .ok_or_else(|| "la selección recibida no es válida".to_string())?;
    Ok(Rect::new(number(0)?, number(1)?, width, height))
}

/// Finishes a region whose pixels the overlay already flattened (shapes included).
///
/// The PNG arrives as the raw IPC body, so the metadata travels in headers — same channel
/// the editor's `save_edited` uses. A flattened image replaces the crop `finish_region`
/// would take, but the monitor is still validated here to place the floating thumbnail,
/// pins and the editor where the user selected.
#[tauri::command]
pub fn finish_region_edited(app: AppHandle, request: Request<'_>) -> Result<(), String> {
    let header = |name: &str| {
        request
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
    };
    let index = header("x-index")
        .ok_or_else(|| "no se recibió el monitor de la selección".to_string())?
        .parse::<u32>()
        .map_err(|_| "el monitor de la selección no es válido".to_string())?;
    let rect = parse_rect_header(
        &header("x-rect").ok_or_else(|| "no se recibió la selección".to_string())?,
    )?;
    let intent = CaptureIntent::parse(&header("x-intent").unwrap_or_else(|| "both".to_string()))?;
    let post = header("x-post")
        .map(|value| PostAction::parse(&value))
        .transpose()?;

    let bytes = match request.body() {
        InvokeBody::Raw(bytes) => bytes,
        InvokeBody::Json(_) => {
            return Err("se esperaba la imagen editada como cuerpo binario".to_string())
        }
    };
    let image = image::load_from_memory(bytes)
        .map_err(|err| format!("no se pudo leer la imagen editada: {err}"))?
        .to_rgba8();

    let origin = app
        .state::<CaptureState>()
        .with(|session| {
            let monitor = session
                .monitors
                .iter()
                .find(|monitor| monitor.index == index)
                .ok_or(CaptureError::UnknownMonitor(index))?;
            Ok(Rect::new(
                monitor.rect.x + rect.x,
                monitor.rect.y + rect.y,
                image.width(),
                image.height(),
            ))
        })
        .map_err(|err| err.to_string())?;

    close_overlays_and_clear(&app)?;
    hand_to_output(&app, image, intent, Some(origin), post);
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

/// Starts the recording after an explicit confirmation from the overlay.
///
/// The encoder start (WGC + WASAPI) runs on the blocking pool: doing it on the webview
/// command thread froze the whole event loop, hotkeys included.
async fn start_confirmed_recording(
    app: AppHandle,
    target: Target,
    audio: AudioMode,
    fps: u32,
) -> Result<(), String> {
    let state = app.state::<CaptureState>();
    if !state.begin_recording() {
        // `Idle`/`Closing` means the selection was already cancelled or confirmed.
        return Err(CaptureError::Busy.to_string());
    }
    if let Err(err) = close_overlays_and_clear(&app) {
        state.fail(&app);
        return Err(err);
    }

    let handle = app.clone();
    let started = tauri::async_runtime::spawn_blocking(move || {
        crate::record::start(&handle, target, audio, fps)
    })
    .await
    .map_err(|err| format!("no se pudo iniciar la grabación: {err}"))?;

    if let Err(err) = started {
        app.state::<CaptureState>().fail(&app);
        return Err(err);
    }
    Ok(())
}

/// Region chosen in record mode: records that monitor region.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn finish_record_region(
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

    start_confirmed_recording(app, target, audio, fps).await
}

/// Window clicked in record mode: records the part of it inside the clicked monitor.
#[tauri::command]
pub async fn finish_record_window(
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

    start_confirmed_recording(app, target, audio, fps).await
}

/// `F` in the record overlay: records the whole monitor.
#[tauri::command]
pub async fn finish_record_fullscreen(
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

    start_confirmed_recording(app, target, audio, fps).await
}

/// Esc in the record overlay: no recording, just close.
#[tauri::command]
pub fn cancel_record_selection(app: AppHandle) -> Result<(), String> {
    close_overlays_and_clear(&app)
}

/// Releases the session once a recording stops, cancels or fails.
pub fn release(app: &AppHandle) {
    if let Some(state) = app.try_state::<CaptureState>() {
        state.reset_phase();
    }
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
        // Handoff only feeds the post action: nothing reaches the disk or the clipboard.
        assert!(!CaptureIntent::Handoff.saves());
        assert!(!CaptureIntent::Handoff.copies(true));
        assert!(!CaptureIntent::Handoff.copies(false));
    }

    #[test]
    fn handoff_parses_from_its_wire_name() {
        assert_eq!(CaptureIntent::parse("handoff"), Ok(CaptureIntent::Handoff));
        assert_eq!(CaptureIntent::parse("both"), Ok(CaptureIntent::Both));
        assert_eq!(CaptureIntent::parse("copy"), Ok(CaptureIntent::Copy));
        assert_eq!(CaptureIntent::parse("save"), Ok(CaptureIntent::Save));
        assert!(CaptureIntent::parse("deshacer").is_err());
        // No accidental fallback: an unknown intent must never become a saving one.
        assert_eq!(CaptureIntent::parse("Handoff"), Err("intención de captura desconocida: Handoff".to_string()));
    }

    #[test]
    fn post_actions_parse_from_their_wire_names() {
        assert_eq!(PostAction::parse("edit"), Ok(PostAction::Edit));
        assert_eq!(PostAction::parse("pin"), Ok(PostAction::Pin));
        assert_eq!(PostAction::parse("ocr"), Ok(PostAction::Ocr));
        assert!(PostAction::parse("").is_err());
    }

    #[test]
    fn intent_deserialises_from_camel_case() {
        let both: CaptureIntent = serde_json::from_str("\"both\"").expect("both");
        let copy: CaptureIntent = serde_json::from_str("\"copy\"").expect("copy");
        let handoff: CaptureIntent = serde_json::from_str("\"handoff\"").expect("handoff");
        assert_eq!(both, CaptureIntent::Both);
        assert_eq!(copy, CaptureIntent::Copy);
        assert_eq!(handoff, CaptureIntent::Handoff);
    }

    #[test]
    fn edited_rect_header_is_parsed() {
        assert_eq!(parse_rect_header("10,20,300,200"), Ok(Rect::new(10, 20, 300, 200)));
        assert_eq!(parse_rect_header(" -5 , 7 , 1 , 2 "), Ok(Rect::new(-5, 7, 1, 2)));
        assert!(parse_rect_header("10,20,300").is_err());
        assert!(parse_rect_header("10,20,0,200").is_err());
        assert!(parse_rect_header("10,20,-3,200").is_err());
        assert!(parse_rect_header("a,b,c,d").is_err());
    }

    #[test]
    fn escape_during_record_selection_never_starts_a_recording() {
        let mut machine = SessionMachine::default();
        assert!(machine.begin_selection());
        assert_eq!(machine.phase(), Phase::Selecting);

        // Escape in the record overlay.
        machine.cancel();

        assert_eq!(machine.phase(), Phase::Idle);
        // A queued/stale confirmation arriving after the cancel must not record anything.
        assert!(!machine.begin_recording());
        assert_eq!(machine.phase(), Phase::Idle);
    }

    #[test]
    fn a_second_trigger_while_selecting_is_rejected() {
        let mut machine = SessionMachine::default();
        assert!(machine.begin_selection());
        assert!(!machine.begin_selection());
        assert_eq!(machine.phase(), Phase::Selecting);
    }

    #[test]
    fn recording_starts_only_from_a_confirmed_selection() {
        let mut machine = SessionMachine::default();
        assert!(!machine.begin_recording(), "Idle cannot record");

        assert!(machine.begin_selection());
        assert!(machine.begin_recording());
        assert_eq!(machine.phase(), Phase::Recording);
        assert!(!machine.begin_selection(), "recording blocks new captures");

        machine.cancel();
        assert_eq!(machine.phase(), Phase::Idle);
    }

    #[test]
    fn closing_waits_for_the_overlays_then_returns_to_idle() {
        let mut machine = SessionMachine::default();
        assert!(machine.begin_selection());

        machine.begin_closing();
        assert_eq!(machine.phase(), Phase::Closing);
        assert!(!machine.begin_selection(), "closing overlays block new captures");

        machine.settle();
        assert_eq!(machine.phase(), Phase::Idle);
        assert!(machine.begin_selection());
    }

    #[test]
    fn closing_never_downgrades_a_running_recording() {
        let mut machine = SessionMachine::default();
        assert!(machine.begin_selection());
        assert!(machine.begin_recording());

        machine.begin_closing();
        machine.settle();

        assert_eq!(machine.phase(), Phase::Recording);
    }
}
