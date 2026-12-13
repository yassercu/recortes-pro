//! Annotation editor and pinned-image windows (SPEC §4–§5).
//!
//! The heavy lifting (drawing, history) lives in the frontend; this module only owns the
//! window lifecycle, the sizing rules and the commands that move pixels in and out:
//! the original capture is served as PNG, the flattened result comes back as raw bytes.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

use crate::capture::geometry::Rect;
use crate::handoff::{Capture, HandoffState};
use crate::output::{self, CaptureRecord};

/// Logical pixels reserved for the editor chrome (top toolbar + status bar).
const EDITOR_CHROME: f64 = 64.0;
const EDITOR_MIN_WIDTH: f64 = 720.0;
const EDITOR_MIN_HEIGHT: f64 = 480.0;
/// The editor never grows past this share of its monitor.
const EDITOR_MAX_RATIO: f64 = 0.85;
/// Pins never grow past this share of their monitor.
const PIN_MAX_RATIO: f64 = 0.80;
const PIN_MARGIN: i32 = 8;
/// Windows cannot be smaller than this, whatever the image looks like.
const MIN_WINDOW: f64 = 160.0;

/// Sequence for the `pin-<n>` window labels (several pins may be open at once).
static PIN_SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, thiserror::Error)]
pub enum AnnotateError {
    #[error(transparent)]
    Handoff(#[from] crate::handoff::HandoffError),
    #[error("la imagen recibida no es un PNG válido: {0}")]
    Decode(String),
    #[error("se esperaban los bytes PNG de la imagen editada")]
    NoBytes,
    #[error("método de guardado desconocido: {0}")]
    UnknownMode(String),
    #[error("la ruta de guardado recibida no es válida")]
    BadPath,
    #[error("no se recibió ninguna captura que guardar")]
    NoCapture,
    #[error("la captura no tiene archivo original que reemplazar")]
    NoOriginal,
    #[error(transparent)]
    Output(#[from] output::OutputError),
}

/// How the flattened image leaves the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveMode {
    /// Clipboard only.
    Copy,
    /// Autosave into the configured folder.
    Save,
    /// Save to the path picked in the native dialog.
    SaveAs,
    /// Overwrite the file the capture was saved to (only when it has one).
    Replace,
}

impl SaveMode {
    pub fn parse(value: &str) -> Result<Self, AnnotateError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "copy" => Ok(Self::Copy),
            "save" => Ok(Self::Save),
            "saveas" => Ok(Self::SaveAs),
            "replace" => Ok(Self::Replace),
            other => Err(AnnotateError::UnknownMode(other.to_string())),
        }
    }
}

/// Monitor geometry reduced to what the placement maths needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonitorArea {
    pub rect: Rect,
    pub scale: f64,
}

impl MonitorArea {
    fn logical(self) -> (f64, f64) {
        let scale = if self.scale > 0.0 { self.scale } else { 1.0 };
        (f64::from(self.rect.width) / scale, f64::from(self.rect.height) / scale)
    }

    fn physical(self, logical: (f64, f64)) -> (i32, i32) {
        let scale = if self.scale > 0.0 { self.scale } else { 1.0 };
        (
            (logical.0 * scale).round().max(MIN_WINDOW) as i32,
            (logical.1 * scale).round().max(MIN_WINDOW) as i32,
        )
    }
}

/// Editor size in logical pixels: image at 1:1, capped to 85 % of the monitor, plus chrome.
#[must_use]
pub fn editor_window_size(image: (u32, u32), area: MonitorArea) -> (f64, f64) {
    let (monitor_width, monitor_height) = area.logical();
    let max_width = (monitor_width * EDITOR_MAX_RATIO).max(MIN_WINDOW);
    let max_height = (monitor_height * EDITOR_MAX_RATIO).max(MIN_WINDOW);
    let scale = if area.scale > 0.0 { area.scale } else { 1.0 };

    let width = (f64::from(image.0) / scale)
        .min(max_width)
        .max(EDITOR_MIN_WIDTH.min(max_width));
    let height = (f64::from(image.1) / scale + EDITOR_CHROME)
        .min(max_height)
        .max(EDITOR_MIN_HEIGHT.min(max_height));
    (width.round(), height.round())
}

/// Pin size in logical pixels: image at 1:1, capped to 80 % of the monitor.
#[must_use]
pub fn pin_window_size(image: (u32, u32), area: MonitorArea) -> (f64, f64) {
    let (monitor_width, monitor_height) = area.logical();
    let max_width = (monitor_width * PIN_MAX_RATIO).max(MIN_WINDOW);
    let max_height = (monitor_height * PIN_MAX_RATIO).max(MIN_WINDOW);
    let scale = if area.scale > 0.0 { area.scale } else { 1.0 };

    let width = (f64::from(image.0) / scale).min(max_width).max(MIN_WINDOW);
    let height = (f64::from(image.1) / scale).min(max_height).max(MIN_WINDOW);
    (width.round(), height.round())
}

/// Top-left corner for a pin: over the captured region, or centred when there is none.
#[must_use]
pub fn pin_position(origin: Option<Rect>, size: (u32, u32), area: MonitorArea) -> (i32, i32) {
    let width = (f64::from(size.0) * area.scale).round() as i32;
    let height = (f64::from(size.1) * area.scale).round() as i32;
    let monitor = area.rect;

    let (x, y) = match origin {
        Some(rect) => (rect.x, rect.y),
        None => (
            monitor.x + (monitor.width as i32 - width) / 2,
            monitor.y + (monitor.height as i32 - height) / 2,
        ),
    };
    (clamp_inside(x, width, monitor.x, monitor.width), clamp_inside(y, height, monitor.y, monitor.height))
}

fn clamp_inside(value: i32, size: i32, start: i32, span: u32) -> i32 {
    let lowest = start + PIN_MARGIN;
    let highest = start + span as i32 - size - PIN_MARGIN;
    if highest < lowest {
        return lowest;
    }
    value.clamp(lowest, highest)
}

/// Runs the mini-toolbar extra action for a freshly registered capture.
pub fn dispatch(app: &AppHandle, action: crate::capture::PostAction, id: u64) -> Result<(), String> {
    use crate::capture::PostAction;

    match action {
        PostAction::Edit => open_editor(app.clone(), id),
        PostAction::Pin => open_pin(app.clone(), id),
        PostAction::Ocr => {
            let handle = app.clone();
            std::thread::spawn(move || {
                if let Err(err) = crate::ocr::run_for_capture(&handle, id) {
                    eprintln!("[ocr] {err}");
                    let _ = handle.emit("capture-failed", err);
                }
            });
            Ok(())
        }
    }
}

/// Label used by the editor window and the `editor-*` capabilities.
#[must_use]
pub fn editor_label(id: u64) -> String {
    format!("editor-{id}")
}

fn monitor_area(app: &AppHandle, origin: Option<Rect>) -> MonitorArea {
    let point = origin.map(|rect| {
        (f64::from(rect.x) + f64::from(rect.width) / 2.0, f64::from(rect.y) + f64::from(rect.height) / 2.0)
    });
    let monitor = point
        .and_then(|(x, y)| app.monitor_from_point(x, y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())
        .or_else(|| app.available_monitors().ok().and_then(|list| list.into_iter().next()));

    match monitor {
        Some(monitor) => MonitorArea {
            rect: Rect::new(
                monitor.position().x,
                monitor.position().y,
                monitor.size().width,
                monitor.size().height,
            ),
            scale: monitor.scale_factor(),
        },
        None => MonitorArea { rect: Rect::new(0, 0, 1920, 1080), scale: 1.0 },
    }
}

fn load_capture(app: &AppHandle, id: u64) -> Result<Capture, AnnotateError> {
    Ok(app.state::<HandoffState>().get(id)?)
}

/// Opens (or focuses) the annotation editor for a capture.
#[tauri::command]
pub fn open_editor(app: AppHandle, id: u64) -> Result<(), String> {
    let capture = load_capture(&app, id).map_err(|err| err.to_string())?;
    let label = editor_label(id);
    if let Some(window) = app.get_webview_window(&label) {
        window.show().map_err(|err| err.to_string())?;
        return window.set_focus().map_err(|err| err.to_string());
    }

    let area = monitor_area(&app, capture.origin);
    let (width, height) = editor_window_size(capture.size(), area);
    let (physical_width, physical_height) = area.physical((width, height));
    let x = area.rect.x + (area.rect.width as i32 - physical_width) / 2;
    let y = area.rect.y + (area.rect.height as i32 - physical_height) / 2;
    let min_width = EDITOR_MIN_WIDTH.min(area.logical().0);
    let min_height = EDITOR_MIN_HEIGHT.min(area.logical().1);

    // Building a WebView2 window on the command thread blocks the event loop: the webview
    // never loads and the invoke never resolves. Build it on a worker thread instead.
    std::thread::spawn(move || {
        let builder = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App("editor.html".into()))
            .title(format!("Editor — captura {id}"))
            .inner_size(width, height)
            .min_inner_size(min_width, min_height)
            .resizable(true)
            .center();
        if let Err(err) = builder.build() {
            eprintln!("[annotate] no se pudo abrir el editor {id}: {err}");
            return;
        }
        if let Some(window) = app.get_webview_window(&label) {
            if let Err(err) = window.set_position(PhysicalPosition::new(x, y)) {
                eprintln!("[annotate] no se pudo colocar el editor {id}: {err}");
            }
            if let Err(err) = window.set_focus() {
                eprintln!("[annotate] no se pudo enfocar el editor {id}: {err}");
            }
        }
    });
    Ok(())
}

/// Opens a new always-on-top pin showing the capture.
#[tauri::command]
pub fn open_pin(app: AppHandle, id: u64) -> Result<(), String> {
    let capture = load_capture(&app, id).map_err(|err| err.to_string())?;
    let area = monitor_area(&app, capture.origin);
    let (width, height) = pin_window_size(capture.size(), area);
    let size = (width.round() as u32, height.round() as u32);
    let physical = area.physical((width, height));
    let (x, y) = pin_position(capture.origin, size, area);

    let index = PIN_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let label = format!("pin-{index}");
    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.close();
    }

    // Building a WebView2 window on the command thread blocks the event loop: the webview
    // never loads and the invoke never resolves. Build it on a worker thread instead.
    std::thread::spawn(move || {
        let url = WebviewUrl::App(format!("pin.html?id={id}").into());
        let builder = WebviewWindowBuilder::new(&app, &label, url)
            .title("Imagen fijada — guiño")
            .inner_size(width, height)
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .shadow(false)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .focused(true);
        if let Err(err) = builder.build() {
            eprintln!("[annotate] no se pudo fijar la captura {id}: {err}");
            return;
        }
        if let Some(window) = app.get_webview_window(&label) {
            let size = PhysicalSize::new(physical.0 as u32, physical.1 as u32);
            if let Err(err) = window.set_size(size) {
                eprintln!("[annotate] no se pudo dimensionar el pin de {id}: {err}");
            }
            if let Err(err) = window.set_position(PhysicalPosition::new(x, y)) {
                eprintln!("[annotate] no se pudo colocar el pin de {id}: {err}");
            }
        }
    });
    Ok(())
}

/// Serves the original capture as PNG bytes (used by the editor and the pin).
#[tauri::command]
pub fn get_capture_png(app: AppHandle, id: u64) -> Result<Response, String> {
    let capture = load_capture(&app, id).map_err(|err| err.to_string())?;
    let bytes = output::encode_png(&capture.image).map_err(|err| err.to_string())?;
    Ok(Response::new(bytes))
}

/// Copies a registered capture to the clipboard (pin context menu).
#[tauri::command]
pub fn copy_capture(app: AppHandle, id: u64) -> Result<(), String> {
    let capture = load_capture(&app, id).map_err(|err| err.to_string())?;
    output::copy_image(&app, &capture.image).map_err(|err| err.to_string())
}

/// Autosaves a registered capture into the configured folder (pin context menu).
#[tauri::command]
pub fn save_capture(app: AppHandle, id: u64) -> Result<CaptureRecord, String> {
    let capture = load_capture(&app, id).map_err(|err| err.to_string())?;
    let settings = crate::settings::load(&app)?;
    let path = output::autosave(&settings, &capture.image).map_err(|err| err.to_string())?;
    Ok(CaptureRecord::saved(id, capture.size(), Some(path), false))
}

/// Decodes the raw PNG body of a request.
fn request_image(request: &Request<'_>) -> Result<image::RgbaImage, AnnotateError> {
    let bytes = match request.body() {
        InvokeBody::Raw(bytes) => bytes,
        InvokeBody::Json(_) => return Err(AnnotateError::NoBytes),
    };
    image::load_from_memory(bytes)
        .map_err(|err| AnnotateError::Decode(err.to_string()))
        .map(|decoded| decoded.to_rgba8())
}

fn header_text(request: &Request<'_>, name: &str) -> Option<String> {
    request
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
}

/// Hex-encoded UTF-8 path (HTTP headers cannot carry arbitrary Unicode).
#[must_use]
pub fn decode_hex_path(value: &str) -> Option<String> {
    if !value.is_ascii() || !value.len().is_multiple_of(2) {
        return None;
    }
    let mut bytes = Vec::with_capacity(value.len() / 2);
    for pair in value.as_bytes().as_chunks::<2>().0 {
        let text = std::str::from_utf8(pair).ok()?;
        bytes.push(u8::from_str_radix(text, 16).ok()?);
    }
    String::from_utf8(bytes).ok()
}

/// Registers a flattened editor image so OCR and "Fijar" can reuse it.
#[tauri::command]
pub fn register_edited(app: AppHandle, request: Request<'_>) -> Result<u64, String> {
    let image = request_image(&request).map_err(|err| err.to_string())?;
    let id = app
        .state::<HandoffState>()
        .insert(image, None)
        .map_err(|err| err.to_string())?;
    Ok(id)
}

/// Saves the flattened editor image: clipboard, autosave or an explicit path.
#[tauri::command]
pub fn save_edited(app: AppHandle, request: Request<'_>) -> Result<CaptureRecord, String> {
    let id = header_text(&request, "x-capture-id")
        .and_then(|value| value.parse::<u64>().ok())
        .ok_or_else(|| AnnotateError::NoCapture.to_string())?;
    let mode = SaveMode::parse(&header_text(&request, "x-save-mode").unwrap_or_else(|| "copy".into()))
        .map_err(|err| err.to_string())?;
    let path = header_text(&request, "x-save-path")
        .map(|value| decode_hex_path(&value).ok_or_else(|| AnnotateError::BadPath.to_string()))
        .transpose()?;

    let image = request_image(&request).map_err(|err| err.to_string())?;
    let size = (image.width(), image.height());

    match mode {
        SaveMode::Copy => {
            output::copy_image(&app, &image).map_err(|err| err.to_string())?;
            Ok(CaptureRecord::saved(id, size, None, true))
        }
        SaveMode::Save => {
            let settings = crate::settings::load(&app)?;
            let saved = output::autosave(&settings, &image).map_err(|err| err.to_string())?;
            Ok(CaptureRecord::saved(id, size, Some(saved), false))
        }
        SaveMode::SaveAs => {
            let target = PathBuf::from(path.ok_or_else(|| AnnotateError::BadPath.to_string())?);
            output::write_to_path(&target, &image).map_err(|err| err.to_string())?;
            Ok(CaptureRecord::saved(id, size, Some(target), false))
        }
        SaveMode::Replace => {
            let original = app
                .state::<output::OutputState>()
                .capture_path(id)
                .ok_or_else(|| AnnotateError::NoOriginal.to_string())?;
            output::write_to_path(&original, &image).map_err(|err| err.to_string())?;
            Ok(CaptureRecord::saved(id, size, Some(original), false))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(width: u32, height: u32, scale: f64) -> MonitorArea {
        MonitorArea { rect: Rect::new(0, 0, width, height), scale }
    }

    #[test]
    fn editor_matches_small_images_at_scale_one() {
        let size = editor_window_size((1280, 720), area(1920, 1080, 1.0));
        assert_eq!(size, (1280.0, 784.0));
    }

    #[test]
    fn editor_caps_huge_images_to_eighty_five_percent() {
        // 3840×2160 physical at 150 % → 2560×1440 logical on a 2560×1440 monitor.
        let size = editor_window_size((3840, 2160), area(3840, 2160, 1.5));
        assert_eq!(size, (2176.0, 1224.0));
    }

    #[test]
    fn editor_keeps_its_minimum_size() {
        let size = editor_window_size((100, 80), area(1920, 1080, 1.0));
        assert_eq!(size, (720.0, 480.0));
    }

    #[test]
    fn editor_shrinks_the_minimum_on_tiny_monitors() {
        let size = editor_window_size((100, 80), area(800, 600, 1.0));
        assert_eq!(size, (680.0, 480.0));
    }

    #[test]
    fn pin_uses_the_image_size_until_eighty_percent() {
        assert_eq!(pin_window_size((800, 600), area(1920, 1080, 1.0)), (800.0, 600.0));
        assert_eq!(pin_window_size((3000, 1000), area(1920, 1080, 1.0)), (1536.0, 864.0));
    }

    #[test]
    fn pin_sits_on_the_capture_when_it_fits() {
        let position = pin_position(
            Some(Rect::new(100, 50, 200, 100)),
            (800, 600),
            area(1920, 1080, 1.0),
        );
        assert_eq!(position, (100, 50));
    }

    #[test]
    fn pin_is_clamped_inside_the_monitor() {
        let position = pin_position(
            Some(Rect::new(1800, 1000, 100, 80)),
            (800, 600),
            area(1920, 1080, 1.0),
        );
        assert_eq!(position, (1112, 472));
    }

    #[test]
    fn pin_is_centred_without_an_origin() {
        let position = pin_position(None, (800, 600), area(1920, 1080, 1.0));
        assert_eq!(position, (560, 240));
    }

    #[test]
    fn labels_and_modes_are_stable() {
        assert_eq!(editor_label(7), "editor-7");
        assert_eq!(SaveMode::parse("copy").expect("copy"), SaveMode::Copy);
        assert_eq!(SaveMode::parse(" SaveAs ").expect("saveAs"), SaveMode::SaveAs);
        assert_eq!(SaveMode::parse("replace").expect("replace"), SaveMode::Replace);
        assert!(SaveMode::parse("print").is_err());
    }

    #[test]
    fn hex_paths_round_trip_unicode() {
        let original = "C:\\Users\\yconf\\Pictures\\guiño\\córte.png";
        let encoded: String = original.bytes().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(decode_hex_path(&encoded).as_deref(), Some(original));
        assert_eq!(decode_hex_path("zz"), None);
        assert_eq!(decode_hex_path("abc"), None);
    }
}
