//! Post-capture pipeline: clipboard, autosave, history and the floating thumbnail (SPEC §3).

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{DateTime, Local};
use image::{ImageEncoder, RgbaImage};
use serde::Serialize;
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_opener::OpenerExt;

use crate::capture::geometry::{self, Rect};
use crate::capture::CaptureIntent;
use crate::settings::{self, ImageFormat, Settings};

/// JPEG quality for `.jpg` captures.
const JPEG_QUALITY: u8 = 92;
/// Thumbnail toast size and margin.
const THUMB_WIDTH: u32 = 300;
const THUMB_HEIGHT: u32 = 200;
const THUMB_MARGIN: i32 = 16;
/// How many captures stay in the in-memory history.
const HISTORY_LIMIT: usize = 50;

#[derive(Debug, thiserror::Error)]
pub enum OutputError {
    #[error("no se pudieron leer los ajustes: {0}")]
    Settings(String),
    #[error("no se pudo preparar la carpeta de destino {0}: {1}")]
    Folder(String, String),
    #[error("no se pudo codificar la imagen: {0}")]
    Encode(#[from] image::ImageError),
    #[error("no se pudo escribir {0}: {1}")]
    Write(String, String),
    #[error("no se pudo copiar al portapapeles: {0}")]
    Clipboard(String),
    #[error("no se pudo abrir la miniatura: {0}")]
    Window(String),
    #[error("estado de salida bloqueado")]
    Poisoned,
    #[error("no hay ninguna captura reciente")]
    NoCapture,
    #[error("no se pudo registrar la captura: {0}")]
    Handoff(String),
}

/// What happened to a finished capture, mirrored to the frontend.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureRecord {
    /// Id inside [`crate::handoff`], used by the editor, pins and OCR.
    pub id: u64,
    pub path: Option<String>,
    pub width: u32,
    pub height: u32,
    pub created_at: String,
    pub copied: bool,
}

impl CaptureRecord {
    /// Builds a record for an image that was saved/copied outside the capture pipeline.
    #[must_use]
    pub fn saved(
        id: u64,
        size: (u32, u32),
        path: Option<PathBuf>,
        copied: bool,
    ) -> Self {
        Self {
            id,
            path: path.map(|value| value.to_string_lossy().into_owned()),
            width: size.0,
            height: size.1,
            created_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            copied,
        }
    }
}

#[derive(Default)]
pub struct OutputState(Mutex<OutputInner>);

#[derive(Default)]
struct OutputInner {
    last: Option<CaptureRecord>,
    preview: Option<Vec<u8>>,
    history: Vec<String>,
    /// File written for each delivered capture, so the editor can replace it in place.
    paths: HashMap<u64, PathBuf>,
}

impl OutputState {
    fn update(&self, record: &CaptureRecord, preview: Vec<u8>) -> Result<(), OutputError> {
        let mut guard = self.0.lock().map_err(|_| OutputError::Poisoned)?;
        guard.last = Some(record.clone());
        guard.preview = Some(preview);
        if let Some(path) = &record.path {
            guard.history.insert(0, path.clone());
            guard.history.truncate(HISTORY_LIMIT);
            guard.paths.insert(record.id, PathBuf::from(path));
        }
        Ok(())
    }

    /// Original file of a capture, or `None` when it was never written to disk.
    #[must_use]
    pub fn capture_path(&self, id: u64) -> Option<PathBuf> {
        let guard = self.0.lock().ok()?;
        guard.paths.get(&id).cloned()
    }
}

/// Runs the whole output pipeline for a finished crop.
///
/// The image is registered in the handoff store first so the thumbnail, the editor, pins
/// and OCR can all reach the exact pixels that were captured.
pub fn deliver(
    app: &AppHandle,
    image: RgbaImage,
    intent: CaptureIntent,
    origin: Option<Rect>,
) -> Result<CaptureRecord, OutputError> {
    let settings = settings::load(app).map_err(OutputError::Settings)?;
    let preview = encode_png(&image)?;
    let id = app
        .state::<crate::handoff::HandoffState>()
        .insert(image.clone(), origin)
        .map_err(|err| OutputError::Handoff(err.to_string()))?;

    let mut record = CaptureRecord {
        id,
        path: None,
        width: image.width(),
        height: image.height(),
        created_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        copied: false,
    };

    if intent.saves() {
        let path = autosave(&settings, &image)?;
        record.path = Some(path.to_string_lossy().into_owned());
    }

    if intent.copies(settings.copy_to_clipboard) {
        match copy_image(app, &image) {
            Ok(()) => record.copied = true,
            // Losing the clipboard must not throw away a file that was saved correctly.
            Err(err) => eprintln!("[output] {err}"),
        }
    }

    app.state::<OutputState>().update(&record, preview)?;

    // A handoff (editor/pin/OCR) opens its own window: the floating thumbnail would only
    // cover it, and nothing was written to disk anyway.
    if settings.show_thumbnail && !matches!(intent, CaptureIntent::Handoff) {
        if let Err(err) = show_thumbnail(app, &record) {
            eprintln!("[output] no se pudo mostrar la miniatura: {err}");
        }
    }
    Ok(record)
}

/// Writes `image` into the configured folder using the filename template.
pub fn autosave(settings: &Settings, image: &RgbaImage) -> Result<PathBuf, OutputError> {
    let folder = PathBuf::from(&settings.save_folder);
    fs::create_dir_all(&folder)
        .map_err(|err| OutputError::Folder(folder.display().to_string(), err.to_string()))?;

    let extension = match settings.image_format {
        ImageFormat::Png => "png",
        ImageFormat::Jpg => "jpg",
    };
    let stem = render_template(&settings.filename_template, &Local::now());
    let path = unique_path(&folder, &stem, extension);

    match settings.image_format {
        ImageFormat::Png => write_png(&path, image),
        ImageFormat::Jpg => write_jpg(&path, image),
    }?;
    Ok(path)
}

fn write_png(path: &Path, image: &RgbaImage) -> Result<(), OutputError> {
    let file = File::create(path).map_err(|err| OutputError::Write(path.display().to_string(), err.to_string()))?;
    let mut writer = BufWriter::new(file);
    image::codecs::png::PngEncoder::new(&mut writer)
        .write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgba8)?;
    writer
        .flush()
        .map_err(|err| OutputError::Write(path.display().to_string(), err.to_string()))
}

fn write_jpg(path: &Path, image: &RgbaImage) -> Result<(), OutputError> {
    let rgb = image::DynamicImage::ImageRgba8(image.clone()).to_rgb8();
    let file = File::create(path).map_err(|err| OutputError::Write(path.display().to_string(), err.to_string()))?;
    let mut writer = BufWriter::new(file);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut writer, JPEG_QUALITY).write_image(
        rgb.as_raw(),
        rgb.width(),
        rgb.height(),
        image::ExtendedColorType::Rgb8,
    )?;
    writer
        .flush()
        .map_err(|err| OutputError::Write(path.display().to_string(), err.to_string()))
}

/// Writes `image` to an explicit path, picking PNG or JPEG from the extension.
pub fn write_to_path(path: &Path, image: &RgbaImage) -> Result<(), OutputError> {
    let is_jpeg = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("jpg") || extension.eq_ignore_ascii_case("jpeg")
        });
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|err| OutputError::Folder(parent.display().to_string(), err.to_string()))?;
        }
    }
    if is_jpeg {
        write_jpg(path, image)
    } else {
        write_png(path, image)
    }
}

pub(crate) fn copy_image(app: &AppHandle, image: &RgbaImage) -> Result<(), OutputError> {
    let owned = tauri::image::Image::new_owned(image.as_raw().clone(), image.width(), image.height());
    app.clipboard().write_image(&owned).map_err(|err| OutputError::Clipboard(err.to_string()))
}

/// PNG bytes used by the thumbnail preview, the editor and the "Copiar" button.
pub(crate) fn encode_png(image: &RgbaImage) -> Result<Vec<u8>, OutputError> {
    let mut buffer = Vec::new();
    image::codecs::png::PngEncoder::new(&mut buffer)
        .write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgba8)?;
    Ok(buffer)
}

/// Opens (or repositions) the floating `"thumb"` window on the monitor under the cursor.
pub(crate) fn open_thumb_window(app: &AppHandle) -> Result<(), OutputError> {
    let (x, y) = thumbnail_position(app);
    let window = match app.get_webview_window("thumb") {
        Some(window) => window,
        None => {
            let window = WebviewWindowBuilder::new(app, "thumb", WebviewUrl::App("thumb.html".into()))
                .title("guiño — miniatura")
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
                .map_err(|err| OutputError::Window(err.to_string()))?;
            crate::winutil::exclude_from_capture(&window);
            window
        }
    };

    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|err| OutputError::Window(err.to_string()))?;
    window
        .set_size(PhysicalSize::new(THUMB_WIDTH, THUMB_HEIGHT))
        .map_err(|err| OutputError::Window(err.to_string()))?;
    window.show().map_err(|err| OutputError::Window(err.to_string()))
}

fn show_thumbnail(app: &AppHandle, record: &CaptureRecord) -> Result<(), OutputError> {
    open_thumb_window(app)?;
    app.emit_to("thumb", "thumb-update", record)
        .map_err(|err| OutputError::Window(err.to_string()))
}

fn thumbnail_position(app: &AppHandle) -> (i32, i32) {
    let cursor = app.cursor_position().ok();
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

    let index = cursor
        .as_ref()
        .and_then(|position| {
            geometry::monitor_at(&monitors, position.x as i32, position.y as i32)
        })
        .unwrap_or(0);
    let monitor = monitors
        .get(index)
        .copied()
        .or_else(|| monitors.first().copied())
        .unwrap_or_else(|| Rect::new(0, 0, 1920, 1080));

    geometry::place_bottom_right(monitor, (THUMB_WIDTH, THUMB_HEIGHT), THUMB_MARGIN)
}

/// Replaces the `{yyyy}`-style tokens of the filename template.
#[must_use]
pub fn render_template(template: &str, at: &DateTime<Local>) -> String {
    const TOKENS: [(&str, &str); 6] = [
        ("{yyyy}", "%Y"),
        ("{MM}", "%m"),
        ("{dd}", "%d"),
        ("{HH}", "%H"),
        ("{mm}", "%M"),
        ("{ss}", "%S"),
    ];

    let mut output = String::with_capacity(template.len() + 8);
    let mut rest = template;

    'scan: while !rest.is_empty() {
        for (token, format) in TOKENS {
            if let Some(stripped) = rest.strip_prefix(token) {
                output.push_str(&at.format(format).to_string());
                rest = stripped;
                continue 'scan;
            }
        }
        match rest.chars().next() {
            Some(ch) => {
                output.push(ch);
                rest = &rest[ch.len_utf8()..];
            }
            None => break,
        }
    }

    sanitize_filename(&output)
}

/// Strips characters Windows forbids in file names and repairs reserved device names.
#[must_use]
pub fn sanitize_filename(value: &str) -> String {
    let mut cleaned = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => cleaned.push('_'),
            c if c.is_control() => cleaned.push('_'),
            c => cleaned.push(c),
        }
    }

    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']).to_string();
    if trimmed.is_empty() {
        return "Recorte".to_string();
    }
    if is_reserved_device(&trimmed) {
        return format!("{trimmed}_");
    }
    trimmed
}

fn is_reserved_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    let mut chars = stem.chars();
    let prefix: String = chars.by_ref().take(3).collect();
    let suffix = chars.next();
    matches!(prefix.as_str(), "COM" | "LPT") && matches!(suffix, Some('1'..='9'))
}

/// First free `stem[_n].ext` path inside `dir`.
#[must_use]
pub fn unique_path(dir: &Path, stem: &str, extension: &str) -> PathBuf {
    unique_path_with(dir, stem, extension, |candidate| candidate.exists())
}

/// Same as [`unique_path`] with an injectable existence check (unit-testable).
#[must_use]
pub fn unique_path_with(
    dir: &Path,
    stem: &str,
    extension: &str,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let first = dir.join(format!("{stem}.{extension}"));
    if !exists(&first) {
        return first;
    }
    for suffix in 2..10_000 {
        let candidate = dir.join(format!("{stem}_{suffix}.{extension}"));
        if !exists(&candidate) {
            return candidate;
        }
    }
    dir.join(format!("{stem}_{}.{extension}", Local::now().timestamp_millis()))
}

#[tauri::command]
pub fn get_last_capture(app: AppHandle) -> Result<Option<CaptureRecord>, String> {
    let state = app.state::<OutputState>();
    let guard = state.0.lock().map_err(|_| "estado bloqueado".to_string())?;
    Ok(guard.last.clone())
}

/// Path of the file a capture was saved to (used by the editor's "replace" mode).
#[tauri::command]
pub fn get_capture_path(app: AppHandle, id: u64) -> Result<Option<String>, String> {
    Ok(app
        .state::<OutputState>()
        .capture_path(id)
        .map(|path| path.to_string_lossy().into_owned()))
}

/// PNG preview of the last capture as raw bytes, or an empty buffer.
#[tauri::command]
pub fn get_thumb_preview(app: AppHandle) -> Result<Response, String> {
    let state = app.state::<OutputState>();
    let guard = state.0.lock().map_err(|_| "estado bloqueado".to_string())?;
    Ok(Response::new(guard.preview.clone().unwrap_or_default()))
}

#[tauri::command]
pub fn copy_last_capture(app: AppHandle) -> Result<(), String> {
    let preview = {
        let state = app.state::<OutputState>();
        let guard = state.0.lock().map_err(|_| "estado bloqueado".to_string())?;
        guard.preview.clone().ok_or_else(|| OutputError::NoCapture.to_string())?
    };
    let decoded = image::load_from_memory(&preview)
        .map_err(|err| OutputError::Encode(err).to_string())?
        .to_rgba8();
    copy_image(&app, &decoded).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn open_capture_folder(app: AppHandle) -> Result<(), String> {
    let path = {
        let state = app.state::<OutputState>();
        let guard = state.0.lock().map_err(|_| "estado bloqueado".to_string())?;
        guard
            .last
            .as_ref()
            .and_then(|record| record.path.clone())
            .ok_or_else(|| OutputError::NoCapture.to_string())?
    };
    app.opener().reveal_item_in_dir(Path::new(&path)).map_err(|err| err.to_string())
}

/// Copies arbitrary text (used by the overlay "C" shortcut for hex colours).
#[tauri::command]
pub fn copy_text(app: AppHandle, text: String) -> Result<(), String> {
    app.clipboard().write_text(text).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn stamp() -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 3, 4, 5, 6, 7)
            .single()
            .expect("fecha válida")
    }

    #[test]
    fn template_expands_every_token() {
        assert_eq!(
            render_template("Recorte_{yyyy}-{MM}-{dd}_{HH}{mm}{ss}", &stamp()),
            "Recorte_2026-03-04_050607"
        );
        assert_eq!(render_template("{yyyy}{yyyy}", &stamp()), "20262026");
    }

    #[test]
    fn template_keeps_unknown_tokens_literal() {
        assert_eq!(render_template("captura {SS} {ms}", &stamp()), "captura {SS} {ms}");
    }

    #[test]
    fn template_sanitizes_invalid_characters() {
        assert_eq!(render_template("a/b:c*d?e", &stamp()), "a_b_c_d_e");
        assert_eq!(render_template("   ", &stamp()), "Recorte");
        assert_eq!(render_template("fin.", &stamp()), "fin");
    }

    #[test]
    fn reserved_device_names_are_repaired() {
        assert_eq!(sanitize_filename("CON"), "CON_");
        assert_eq!(sanitize_filename("con.png"), "con.png_");
        assert_eq!(sanitize_filename("LPT1"), "LPT1_");
        assert_eq!(sanitize_filename("COM0"), "COM0");
    }

    #[test]
    fn capture_path_is_empty_until_a_file_is_delivered() {
        let state = OutputState::default();
        assert_eq!(state.capture_path(1), None);
        assert_eq!(state.capture_path(u64::MAX), None);
    }

    #[test]
    fn capture_path_remembers_the_delivered_file() {
        let state = OutputState::default();
        let record = CaptureRecord::saved(7, (10, 10), Some(PathBuf::from("C:\\capturas\\shot.png")), false);
        state.update(&record, Vec::new()).expect("estado libre");
        assert_eq!(state.capture_path(7), Some(PathBuf::from("C:\\capturas\\shot.png")));
        // A capture without a file (clipboard only) never registers a path.
        let copy_only = CaptureRecord::saved(8, (10, 10), None, true);
        state.update(&copy_only, Vec::new()).expect("estado libre");
        assert_eq!(state.capture_path(8), None);
    }

    #[test]
    fn unique_path_appends_a_counter() {
        let dir = Path::new("C:\\capturas");
        let taken = ["C:\\capturas\\shot.png", "C:\\capturas\\shot_2.png"];
        let result = unique_path_with(dir, "shot", "png", |candidate| {
            taken.iter().any(|path| Path::new(path) == candidate)
        });
        assert_eq!(result, PathBuf::from("C:\\capturas\\shot_3.png"));
    }

    #[test]
    fn unique_path_uses_the_first_free_slot() {
        let dir = Path::new("C:\\capturas");
        assert_eq!(
            unique_path_with(dir, "shot", "png", |_| false),
            PathBuf::from("C:\\capturas\\shot.png")
        );
    }

    #[test]
    fn template_handles_year_rollover_and_year_padding() {
        let new_year = Local
            .with_ymd_and_hms(2099, 12, 31, 23, 59, 59)
            .single()
            .expect("fecha válida");
        assert_eq!(
            render_template("{yyyy}-{MM}-{dd}_{HH}{mm}{ss}", &new_year),
            "2099-12-31_235959"
        );
        let after = Local
            .with_ymd_and_hms(2100, 1, 1, 0, 0, 0)
            .single()
            .expect("fecha válida");
        assert_eq!(
            render_template("{yyyy}-{MM}-{dd}_{HH}{mm}{ss}", &after),
            "2100-01-01_000000"
        );
    }

    #[test]
    fn sanitize_keeps_unicode_and_strips_control_characters() {
        assert_eq!(sanitize_filename("capturañ_á"), "capturañ_á");
        assert_eq!(sanitize_filename("a\u{7}b\nc\u{0}d"), "a_b_c_d");
        // Trailing dots/spaces are illegal on Windows and get trimmed away.
        assert_eq!(sanitize_filename("  nombre. . "), "nombre");
        // Every reserved character gone leaves the fallback name.
        assert_eq!(sanitize_filename("..."), "Recorte");
        // Reserved device names survive the trim.
        assert_eq!(sanitize_filename("con."), "con_");
    }

    #[test]
    fn template_output_is_sanitized_like_a_filename() {
        assert_eq!(render_template("CON", &stamp()), "CON_");
        assert_eq!(render_template("a/b/c", &stamp()), "a_b_c");
    }

    #[test]
    fn unique_path_falls_back_to_a_timestamp_when_all_suffixes_are_taken() {
        let dir = Path::new("C:\\capturas");
        let result = unique_path_with(dir, "shot", "png", |_| true);
        let name = result
            .file_name()
            .expect("nombre de archivo")
            .to_string_lossy()
            .into_owned();
        assert!(name.starts_with("shot_"), "name: {name}");
        assert!(name.ends_with(".png"), "name: {name}");
        assert_ne!(name, "shot.png");
    }
}
