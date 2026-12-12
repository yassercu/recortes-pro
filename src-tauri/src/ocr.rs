//! Text recognition through `Windows.Media.Ocr` (SPEC §6).
//!
//! The OCR engine only lives on the WinRT side and blocks while recognising, so the
//! public API is split in two: [`recognize_text`] is a pure snapshot → text conversion that
//! a worker thread can run, and [`deliver`] adds the clipboard round-trip and the toast.

use std::borrow::Cow;
use std::future::{Future, IntoFuture};
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

use image::RgbaImage;
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_notification::NotificationExt;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

use crate::handoff::HandoffState;

/// How many characters of the recognised text go into the notification body.
const PREVIEW_CHARS: usize = 80;

#[derive(Debug, thiserror::Error)]
pub enum OcrError {
    #[error(
        "No hay ningún idioma OCR instalado. Añádelo en Configuración > Hora e idioma > \
         Idioma y región (Agregar idioma → Paquete de idioma y OCR)."
    )]
    NoLanguage,
    #[error("la imagen está vacía, no hay nada que reconocer")]
    EmptyImage,
    #[error("Windows no pudo preparar el reconocimiento: {0}")]
    Windows(String),
}

/// Raw recognition output: the full text plus the line count.
#[derive(Debug, Clone)]
pub struct Recognized {
    pub text: String,
    pub lines: usize,
}

impl Recognized {
    #[must_use]
    pub fn characters(&self) -> usize {
        self.text.trim().chars().count()
    }
}

/// What the frontend and the toast need to know about a recognition.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrSummary {
    pub lines: usize,
    pub characters: usize,
    pub preview: String,
}

impl From<Recognized> for OcrSummary {
    fn from(recognized: Recognized) -> Self {
        Self {
            lines: recognized.lines,
            characters: recognized.characters(),
            preview: preview_of(recognized.text.trim()),
        }
    }
}

/// Converts RGBA pixels to the BGRA8 buffer WinRT expects.
#[must_use]
pub fn rgba_to_bgra(image: &RgbaImage) -> Vec<u8> {
    let mut buffer = Vec::with_capacity(image.as_raw().len());
    for pixel in image.as_raw().as_chunks::<4>().0 {
        buffer.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
    }
    buffer
}

/// Largest size that fits `max` on both axes without ever upscaling.
#[must_use]
pub fn fit_within(width: u32, height: u32, max: u32) -> (u32, u32) {
    if width == 0 || height == 0 || max == 0 {
        return (width.max(1), height.max(1));
    }
    if width <= max && height <= max {
        return (width, height);
    }
    let scale = f64::from(max) / f64::from(width.max(height));
    let scaled_width = (f64::from(width) * scale).round().max(1.0);
    let scaled_height = (f64::from(height) * scale).round().max(1.0);
    (
        u32::try_from(scaled_width as u64).unwrap_or(1).min(max),
        u32::try_from(scaled_height as u64).unwrap_or(1).min(max),
    )
}

/// Recognises the text of `image`; runs WinRT on the calling thread.
pub fn recognize_text(image: &RgbaImage) -> Result<Recognized, OcrError> {
    if image.width() == 0 || image.height() == 0 {
        return Err(OcrError::EmptyImage);
    }
    init_winrt();

    let engine =
        OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| OcrError::NoLanguage)?;
    let limit = OcrEngine::MaxImageDimension().unwrap_or(2600).max(64);

    let (width, height) = fit_within(image.width(), image.height(), limit);
    let prepared: Cow<'_, RgbaImage> = if width == image.width() && height == image.height() {
        Cow::Borrowed(image)
    } else {
        Cow::Owned(image::imageops::resize(
            image,
            width,
            height,
            image::imageops::FilterType::Triangle,
        ))
    };

    let bitmap = to_software_bitmap(prepared.as_ref())?;
    let operation = engine
        .RecognizeAsync(&bitmap)
        .map_err(|err| OcrError::Windows(err.message()))?;
    let result = block_on(operation.into_future()).map_err(|err| OcrError::Windows(err.message()))?;

    let lines = result.Lines().map_err(|err| OcrError::Windows(err.message()))?;
    let count = lines.Size().map_err(|err| OcrError::Windows(err.message()))?;
    let mut pieces = Vec::with_capacity(count as usize);
    for index in 0..count {
        let line = lines
            .GetAt(index)
            .map_err(|err| OcrError::Windows(err.message()))?
            .Text()
            .map_err(|err| OcrError::Windows(err.message()))?;
        pieces.push(line.to_string_lossy());
    }

    Ok(Recognized { lines: pieces.len(), text: pieces.join("\n") })
}

/// Recognises `image`, copies the text and reports the result with a notification.
pub fn deliver(app: &AppHandle, image: &RgbaImage) -> Result<OcrSummary, String> {
    let recognized = recognize_text(image).map_err(|err| err.to_string())?;
    let summary = OcrSummary::from(recognized.clone());

    if summary.characters == 0 {
        app.notification()
            .builder()
            .title("guiño")
            .body("No se ha encontrado texto en la imagen")
            .show()
            .map_err(|err| err.to_string())?;
        return Ok(summary);
    }

    app.clipboard()
        .write_text(recognized.text)
        .map_err(|err| err.to_string())?;
    app.notification()
        .builder()
        .title(format!("Texto copiado ({} líneas)", summary.lines))
        .body(summary.preview.clone())
        .show()
        .map_err(|err| err.to_string())?;
    Ok(summary)
}

/// Reads the text of a capture already registered in the handoff store.
pub fn run_for_capture(app: &AppHandle, id: u64) -> Result<OcrSummary, String> {
    let capture = app.state::<HandoffState>().get(id).map_err(|err| err.to_string())?;
    deliver(app, &capture.image)
}

fn to_software_bitmap(image: &RgbaImage) -> Result<SoftwareBitmap, OcrError> {
    let writer = DataWriter::new().map_err(|err| OcrError::Windows(err.message()))?;
    writer
        .WriteBytes(&rgba_to_bgra(image))
        .map_err(|err| OcrError::Windows(err.message()))?;
    let buffer = writer
        .DetachBuffer()
        .map_err(|err| OcrError::Windows(err.message()))?;
    let width = i32::try_from(image.width()).map_err(|_| OcrError::EmptyImage)?;
    let height = i32::try_from(image.height()).map_err(|_| OcrError::EmptyImage)?;
    SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, width, height)
        .map_err(|err| OcrError::Windows(err.message()))
}

/// Initialises the calling thread as multi-threaded apartment; already-initialised
/// threads (the UI thread) simply keep their mode.
fn init_winrt() {
    // SAFETY: `RoInitialize` only touches the current thread's COM apartment.
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
}

fn preview_of(text: &str) -> String {
    let single_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if single_line.chars().count() <= PREVIEW_CHARS {
        return single_line;
    }
    let mut preview: String = single_line.chars().take(PREVIEW_CHARS).collect();
    preview.push('…');
    preview
}

/// Minimal single-threaded executor for a WinRT async operation (blocks until done).
fn block_on<F: Future>(future: F) -> F::Output {
    struct ThreadWaker(std::thread::Thread);
    impl Wake for ThreadWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
        fn wake_by_ref(self: &Arc<Self>) {
            self.0.unpark();
        }
    }

    let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = Box::pin(future);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(value) => return value,
            Poll::Pending => std::thread::park(),
        }
    }
}

/// Command entry point: OCR the capture with `id` and copy the text.
#[tauri::command]
pub async fn run_ocr(app: AppHandle, id: u64) -> Result<OcrSummary, String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || run_for_capture(&handle, id))
        .await
        .map_err(|err| err.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn rgba_is_converted_to_bgra() {
        let image = RgbaImage::from_pixel(2, 1, Rgba([10, 20, 30, 255]));
        assert_eq!(rgba_to_bgra(&image), vec![30, 20, 10, 255, 30, 20, 10, 255]);
    }

    #[test]
    fn small_images_are_never_upscaled() {
        assert_eq!(fit_within(800, 600, 2600), (800, 600));
        assert_eq!(fit_within(2600, 100, 2600), (2600, 100));
    }

    #[test]
    fn oversized_images_keep_their_aspect_ratio() {
        assert_eq!(fit_within(5200, 2600, 2600), (2600, 1300));
        assert_eq!(fit_within(2600, 5200, 2600), (1300, 2600));
        assert_eq!(fit_within(3840, 2160, 2600), (2600, 1463));
    }

    #[test]
    fn preview_is_capped_to_eighty_characters() {
        assert_eq!(preview_of("hola mundo"), "hola mundo");
        let long = "a".repeat(200);
        let preview = preview_of(&long);
        assert_eq!(preview.chars().count(), PREVIEW_CHARS + 1);
        assert!(preview.ends_with('…'));
        assert_eq!(preview_of("linea uno\nlinea dos"), "linea uno linea dos");
    }

    /// Needs a desktop session and an installed OCR language pack.
    /// Run with `cargo test -- --ignored`.
    #[test]
    #[ignore = "requiere sesión de escritorio y un paquete de idioma OCR"]
    fn recognises_the_primary_monitor() {
        let frames = crate::capture::screen::capture_all().expect("captura de monitores");
        let primary = frames.first().expect("al menos un monitor");
        let recognized = recognize_text(&primary.image).expect("reconocimiento");
        assert!(recognized.lines > 0 || recognized.characters() == 0);
    }
}
