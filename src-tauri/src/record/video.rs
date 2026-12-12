//! Screen recording through the Windows Graphics Capture API (`windows-capture` 2.x).
//!
//! One [`Recorder`] handler owns the encoder and runs on the capture thread created by
//! `start_free_threaded`. Frames arrive as GPU surfaces; they are copied to CPU BGRA
//! buffers, cropped to the even-sized target and pushed with an explicit timestamp so the
//! output follows the wall clock even when frames are dropped by pacing.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows_capture::capture::{CaptureControl, Context, GraphicsCaptureApiHandler};
use windows_capture::encoder::{
    AudioSettingsBuilder, ContainerSettingsBuilder, VideoEncoder, VideoSettingsBuilder,
    VideoSettingsSubType,
};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::monitor::Monitor;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings as CaptureSettings,
};

use super::audio::{AudioBus, TARGET_RATE};

/// Upper bound used when the encoder cannot compute a bitrate from the frame size.
const MAX_BITRATE: u32 = 24_000_000;
/// Minimum bitrate so tiny regions still look clean.
const MIN_BITRATE: u32 = 2_000_000;

#[derive(Debug, thiserror::Error)]
pub enum RecordError {
    #[error("no se pudo crear el codificador: {0}")]
    Encoder(String),
    #[error("no se pudo leer el fotograma: {0}")]
    Frame(String),
    #[error("recorte inválido: {0}")]
    Crop(String),
}

/// Even-sized rectangle inside the captured frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// What to capture and where.
#[derive(Debug, Clone, Copy)]
pub enum Target {
    /// Whole monitor.
    Monitor { index: u32, width: u32, height: u32 },
    /// Region local to a monitor, in physical pixels.
    Region { index: u32, width: u32, height: u32, crop: Crop },
}

impl Target {
    #[must_use]
    pub const fn monitor_index(self) -> u32 {
        match self {
            Self::Monitor { index, .. } | Self::Region { index, .. } => index,
        }
    }

    #[must_use]
    pub const fn source_size(self) -> (u32, u32) {
        match self {
            Self::Monitor { width, height, .. } | Self::Region { width, height, .. } => {
                (width, height)
            }
        }
    }

    /// Crop actually encoded: the requested region clipped to the frame and made even.
    #[must_use]
    pub fn crop(self) -> Crop {
        match self {
            Self::Monitor { width, height, .. } => Crop { x: 0, y: 0, width, height },
            Self::Region { crop, .. } => crop,
        }
    }
}

/// Configuration handed to the capture thread.
pub struct RecordFlags {
    pub path: PathBuf,
    pub target_size: (u32, u32),
    pub source_size: (u32, u32),
    pub crop: Crop,
    pub fps: u32,
    /// Audio mixer drained on every frame. Always present: the Windows media pipeline
    /// ends the stream early when the encoder has a disabled audio track, so "no audio"
    /// recordings feed silence instead of leaving the track off.
    pub audio: Arc<AudioBus>,
    pub paused: Arc<AtomicBool>,
}

/// Capture handler: encoder + pacing + audio drain.
pub struct Recorder {
    encoder: Option<VideoEncoder>,
    flags: RecordFlags,
    started: Instant,
    paused_total: Duration,
    pause_mark: Option<Instant>,
    next_frame: Duration,
    period: Duration,
    audio_frames_sent: u64,
}

impl Recorder {
    /// Finalises the container. Safe to call twice: the second call is a no-op.
    pub fn finish(&mut self) -> Result<(), RecordError> {
        match self.encoder.take() {
            Some(encoder) => encoder.finish().map_err(|err| RecordError::Encoder(err.to_string())),
            None => Ok(()),
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        // The spec requires `finish()` on every exit path, including capture errors.
        if let Some(encoder) = self.encoder.take() {
            if let Err(err) = encoder.finish() {
                eprintln!("[record] no se pudo finalizar el vídeo: {err}");
            }
        }
    }
}

impl GraphicsCaptureApiHandler for Recorder {
    type Flags = RecordFlags;
    type Error = RecordError;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        let flags = ctx.flags;
        let (width, height) = flags.target_size;
        let video = VideoSettingsBuilder::new(width, height)
            .sub_type(VideoSettingsSubType::H264)
            .frame_rate(flags.fps)
            .bitrate(bitrate_for(width, height, flags.fps));

        let audio = AudioSettingsBuilder::new();

        let encoder = VideoEncoder::new(
            video,
            audio,
            ContainerSettingsBuilder::new(),
            &flags.path,
        )
        .map_err(|err| RecordError::Encoder(err.to_string()))?;

        let period = Duration::from_micros(1_000_000 / u64::from(flags.fps.max(1)));
        Ok(Self {
            encoder: Some(encoder),
            flags,
            started: Instant::now(),
            paused_total: Duration::ZERO,
            pause_mark: None,
            next_frame: Duration::ZERO,
            period,
            audio_frames_sent: 0,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        _capture_control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        let now = Instant::now();
        if self.flags.paused.load(Ordering::Relaxed) {
            self.pause_mark.get_or_insert(now);
            return Ok(());
        }
        if let Some(mark) = self.pause_mark.take() {
            self.paused_total += now.saturating_duration_since(mark);
        }

        let elapsed = now
            .saturating_duration_since(self.started)
            .saturating_sub(self.paused_total);
        let Some(next) = pace(elapsed, self.next_frame, self.period) else {
            return Ok(());
        };
        self.next_frame = next;

        let buffer = frame.buffer().map_err(|err| RecordError::Frame(err.to_string()))?;
        let mut scratch = Vec::new();
        let raw = buffer.as_nopadding_buffer(&mut scratch);
        let cropped = crop_bgra_rows(raw, self.flags.source_size, self.flags.crop)?;

        let encoder = self
            .encoder
            .as_mut()
            .ok_or_else(|| RecordError::Encoder("el codificador ya se cerró".into()))?;
        encoder
            .send_frame_buffer(&cropped, ticks(elapsed))
            .map_err(|err| RecordError::Encoder(err.to_string()))?;

        // Audio clock = samples written, matched to the video timeline.
        let target = (elapsed.as_secs_f64() * f64::from(TARGET_RATE)) as u64;
        let delta = target
            .saturating_sub(self.audio_frames_sent)
            .min(u64::from(TARGET_RATE));
        if delta > 0 {
            self.audio_frames_sent += delta;
            let bytes = self.flags.audio.take(delta as usize);
            encoder
                .send_audio_buffer(&bytes, 0)
                .map_err(|err| RecordError::Encoder(err.to_string()))?;
        }

        Ok(())
    }
}

/// Pacing decision: `Some(next_deadline)` to encode this frame, `None` to drop it.
///
/// Frames arriving before their slot are dropped; the deadline jumps forward to the first
/// slot after `elapsed`, so a slow stretch never produces a catch-up burst.
#[must_use]
pub fn pace(elapsed: Duration, next: Duration, period: Duration) -> Option<Duration> {
    if period.is_zero() {
        return Some(next);
    }
    if elapsed.saturating_add(period / 4) < next {
        return None;
    }
    let mut deadline = next;
    while deadline <= elapsed {
        deadline += period;
    }
    Some(deadline)
}

/// 100 ns ticks, the unit used by Media Foundation timestamps.
#[must_use]
pub fn ticks(elapsed: Duration) -> i64 {
    i64::try_from(elapsed.as_nanos() / 100).unwrap_or(i64::MAX)
}

/// Rounds a size down to even numbers (H.264 needs both dimensions even).
#[must_use]
pub fn even_size(width: u32, height: u32) -> (u32, u32) {
    (width & !1, height & !1)
}

/// Fits `crop` inside `source` and makes it even-sized.
#[must_use]
pub fn clip_crop(source: (u32, u32), crop: Crop) -> Crop {
    let x = crop.x.min(source.0.saturating_sub(2));
    let y = crop.y.min(source.1.saturating_sub(2));
    let max_width = source.0.saturating_sub(x);
    let max_height = source.1.saturating_sub(y);
    let (width, height) = even_size(crop.width.min(max_width), crop.height.min(max_height));
    Crop { x, y, width, height }
}

/// Copies a BGRA sub-rectangle out of a top-down no-padding frame buffer, flipping rows
/// to bottom-up order as expected by `VideoEncoder::send_frame_buffer` (Media Foundation).
pub fn crop_bgra_rows(source: &[u8], size: (u32, u32), crop: Crop) -> Result<Vec<u8>, RecordError> {
    let (source_width, source_height) = size;
    let crop = clip_crop(size, crop);
    if crop.width < 2 || crop.height < 2 {
        return Err(RecordError::Crop(format!(
            "{}x{} no es una región grabable",
            crop.width, crop.height
        )));
    }
    let row_bytes = usize::try_from(source_width * 4).unwrap_or(0);
    let expected = row_bytes * usize::try_from(source_height).unwrap_or(0);
    if source.len() < expected {
        return Err(RecordError::Crop(format!(
            "el búfer tiene {} bytes y se esperaban {expected}",
            source.len()
        )));
    }
    if crop.x + crop.width > source_width || crop.y + crop.height > source_height {
        return Err(RecordError::Crop("el recorte se sale del fotograma".into()));
    }

    let line_bytes = usize::try_from(crop.width * 4).unwrap_or(0);
    let start_x = usize::try_from(crop.x * 4).unwrap_or(0);
    let mut output = Vec::with_capacity(line_bytes * usize::try_from(crop.height).unwrap_or(0));
    for row in (0..crop.height).rev() {
        let offset = row_bytes * usize::try_from(crop.y + row).unwrap_or(0) + start_x;
        output.extend_from_slice(&source[offset..offset + line_bytes]);
    }
    Ok(output)
}

/// Bitrate heuristic: 0.1 bits per pixel and frame, clamped to a sane window.
#[must_use]
pub fn bitrate_for(width: u32, height: u32, fps: u32) -> u32 {
    let pixels = u64::from(width) * u64::from(height);
    let raw = pixels * u64::from(fps.max(1)) / 10;
    u32::try_from(raw).unwrap_or(MAX_BITRATE).clamp(MIN_BITRATE, MAX_BITRATE)
}

/// Finds the display monitor matching the index the overlay reported.
fn pick_monitor(index: u32, width: u32, height: u32) -> Result<Monitor, String> {
    let index = usize::try_from(index).map_err(|_| "índice de monitor inválido".to_string())?;
    if let Ok(monitor) = Monitor::from_index(index) {
        let matches = monitor.width().ok() == Some(width) && monitor.height().ok() == Some(height);
        if matches {
            return Ok(monitor);
        }
    }
    let monitors = Monitor::enumerate().map_err(|err| err.to_string())?;
    monitors
        .into_iter()
        .find(|monitor| {
            monitor.width().ok() == Some(width) && monitor.height().ok() == Some(height)
        })
        .ok_or_else(|| format!("no se encontró el monitor de {width}x{height}"))
}

/// Handles returned to the recording manager.
pub struct Session {
    pub control: CaptureControl<Recorder, RecordError>,
    pub paused: Arc<AtomicBool>,
}

/// Starts the capture thread for `target`.
pub fn start(
    target: Target,
    path: PathBuf,
    fps: u32,
    audio: Arc<AudioBus>,
) -> Result<Session, String> {
    let (source_width, source_height) = target.source_size();
    let monitor = pick_monitor(target.monitor_index(), source_width, source_height)?;
    let crop = clip_crop((source_width, source_height), target.crop());
    if crop.width < 2 || crop.height < 2 {
        return Err("la región seleccionada es demasiado pequeña para grabar".into());
    }
    let (width, height) = (crop.width, crop.height);

    let paused = Arc::new(AtomicBool::new(false));
    let flags = RecordFlags {
        path,
        target_size: (width, height),
        source_size: (source_width, source_height),
        crop,
        fps,
        audio,
        paused: Arc::clone(&paused),
    };

    let settings = CaptureSettings::new(
        monitor,
        CursorCaptureSettings::WithCursor,
        DrawBorderSettings::WithoutBorder,
        SecondaryWindowSettings::Include,
        MinimumUpdateIntervalSettings::Custom(Duration::from_micros(
            1_000_000 / u64::from(fps.max(1)),
        )),
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        flags,
    );

    let control = Recorder::start_free_threaded(settings).map_err(|err| err.to_string())?;
    Ok(Session { control, paused })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_size_rounds_down() {
        assert_eq!(even_size(1920, 1080), (1920, 1080));
        assert_eq!(even_size(1919, 1079), (1918, 1078));
        assert_eq!(even_size(1, 1), (0, 0));
    }

    #[test]
    fn clip_crop_stays_inside_and_even() {
        let clipped = clip_crop((1920, 1080), Crop { x: 1910, y: 1070, width: 200, height: 200 });
        assert_eq!(clipped, Crop { x: 1910, y: 1070, width: 10, height: 10 });
        assert_eq!(clip_crop((1920, 1080), Crop { x: 5, y: 5, width: 101, height: 99 }),
            Crop { x: 5, y: 5, width: 100, height: 98 });
    }

    #[test]
    fn clip_crop_rounds_odd_sizes_on_odd_sources() {
        // Odd source: the even requirement must never exceed it.
        assert_eq!(
            clip_crop((1919, 1079), Crop { x: 0, y: 0, width: 1919, height: 1079 }),
            Crop { x: 0, y: 0, width: 1918, height: 1078 }
        );
        // Crop anchored at the last odd column: x clamps so a 2px-wide strip remains.
        assert_eq!(
            clip_crop((1919, 1079), Crop { x: 1918, y: 1078, width: 10, height: 10 }),
            Crop { x: 1917, y: 1077, width: 2, height: 2 }
        );
        // Degenerate sources collapse to a zero crop instead of panicking.
        assert_eq!(
            clip_crop((0, 0), Crop { x: 0, y: 0, width: 10, height: 10 }),
            Crop { x: 0, y: 0, width: 0, height: 0 }
        );
        assert_eq!(
            clip_crop((1, 1), Crop { x: 0, y: 0, width: 1, height: 1 }),
            Crop { x: 0, y: 0, width: 0, height: 0 }
        );
    }

    #[test]
    fn crop_rows_handles_odd_sources_and_edge_crops() {
        // 3x3 odd frame: crop must round down to 2x2 and stay inside the buffer.
        let source = vec![0_u8; 3 * 3 * 4];
        let cropped = crop_bgra_rows(&source, (3, 3), Crop { x: 0, y: 0, width: 3, height: 3 })
            .expect("recorte impar redondeado");
        assert_eq!(cropped.len(), 2 * 2 * 4);
        // Crop anchored on the bottom-right edge of a 4x3 frame.
        let source = vec![0_u8; 4 * 3 * 4];
        let cropped = crop_bgra_rows(&source, (4, 3), Crop { x: 3, y: 2, width: 2, height: 2 })
            .expect("recorte en el borde");
        assert_eq!(cropped.len(), 2 * 2 * 4);
        // Zero-size source reports an error instead of panicking.
        assert!(crop_bgra_rows(&[], (0, 0), Crop { x: 0, y: 0, width: 4, height: 4 }).is_err());
        // One-pixel source cannot produce a 2x2 strip.
        assert!(crop_bgra_rows(&[0_u8; 4], (1, 1), Crop { x: 0, y: 0, width: 1, height: 1 }).is_err());
    }

    #[test]
    fn crop_rows_copies_only_the_region() {
        // 4x3 frame, each pixel's red channel is its x, green is its y.
        let mut source = vec![0_u8; 4 * 3 * 4];
        for y in 0..3_usize {
            for x in 0..4_usize {
                let offset = (y * 4 + x) * 4;
                source[offset] = x as u8;
                source[offset + 1] = y as u8;
                source[offset + 3] = 255;
            }
        }
        let cropped = crop_bgra_rows(&source, (4, 3), Crop { x: 1, y: 1, width: 2, height: 2 })
            .expect("recorte");
        assert_eq!(cropped.len(), 2 * 2 * 4);
        // Bottom-up order for Media Foundation: y=2 row comes before y=1 row.
        assert_eq!(&cropped[0..4], &[1, 2, 0, 255]);
        assert_eq!(&cropped[4..8], &[2, 2, 0, 255]);
        assert_eq!(&cropped[8..12], &[1, 1, 0, 255]);
        assert_eq!(&cropped[12..16], &[2, 1, 0, 255]);
    }

    #[test]
    fn crop_rows_rejects_short_buffers() {
        assert!(crop_bgra_rows(&[0_u8; 8], (4, 4), Crop { x: 0, y: 0, width: 2, height: 2 }).is_err());
    }

    #[test]
    fn pacing_drops_early_frames_and_catches_up() {
        let period = Duration::from_millis(33);
        assert_eq!(pace(Duration::ZERO, Duration::ZERO, period), Some(period));
        assert_eq!(pace(Duration::from_millis(10), Duration::from_millis(33), period), None);
        // A slow stretch only advances the deadline, it never queues frames.
        let next = pace(Duration::from_millis(150), Duration::from_millis(33), period);
        assert_eq!(next, Some(Duration::from_millis(165)));
    }

    #[test]
    fn ticks_use_100ns_units() {
        assert_eq!(ticks(Duration::from_millis(1)), 10_000);
        assert_eq!(ticks(Duration::from_secs(1)), 10_000_000);
    }

    #[test]
    fn bitrate_is_clamped() {
        assert_eq!(bitrate_for(16, 16, 30), MIN_BITRATE);
        assert_eq!(bitrate_for(1920, 1080, 30), 6_220_800);
        assert_eq!(bitrate_for(7680, 4320, 60), MAX_BITRATE);
    }

    /// Deletes the test output unless the caller asked to keep it for inspection.
    fn cleanup(path: &std::path::Path) {
        if std::env::var_os("RECORTES_KEEP_TEST_VIDEO").is_some() {
            eprintln!("[test] vídeo conservado en {}", path.display());
            return;
        }
        let _ = std::fs::remove_file(path);
    }

    /// Records the primary monitor for two seconds without audio.
    ///
    /// Needs a desktop session with a display, hence `#[ignore]`.
    /// Run with `cargo test -- --ignored`.
    #[test]
    #[ignore = "requiere una sesión de escritorio con monitor"]
    fn records_primary_monitor_without_audio() {
        let monitor = Monitor::primary().expect("monitor primario");
        let width = monitor.width().expect("ancho");
        let height = monitor.height().expect("alto");
        let path = std::env::temp_dir().join(format!("recortes-test-{}.mp4", std::process::id()));
        cleanup(&path);

        let session = start(
            Target::Monitor { index: 0, width, height },
            path.clone(),
            30,
            Arc::new(AudioBus::new(1)),
        )
        .expect("iniciar captura");
        std::thread::sleep(Duration::from_millis(2200));

        let callback = session.control.callback();
        session.control.stop().expect("detener captura");
        callback.lock().finish().expect("finalizar vídeo");

        let size = std::fs::metadata(&path).expect("archivo creado").len();
        assert!(size > 10 * 1024, "el mp4 pesa {size} bytes");
        cleanup(&path);
    }

    /// Records the primary monitor for two seconds with the WASAPI loopback track.
    #[test]
    #[ignore = "requiere una sesión de escritorio y un dispositivo de audio"]
    fn records_primary_monitor_with_system_audio() {
        use super::super::audio::AudioSession;
        use crate::settings::AudioMode;

        let monitor = Monitor::primary().expect("monitor primario");
        let width = monitor.width().expect("ancho");
        let height = monitor.height().expect("alto");
        let path =
            std::env::temp_dir().join(format!("recortes-test-audio-{}.mp4", std::process::id()));
        cleanup(&path);

        let (audio, warnings) = AudioSession::start(AudioMode::System);
        if !audio.active {
            eprintln!("[test] sin dispositivo de audio, se omite: {warnings:?}");
            return;
        }

        let session = start(
            Target::Monitor { index: 0, width, height },
            path.clone(),
            30,
            Arc::clone(&audio.bus),
        )
        .expect("iniciar captura");
        std::thread::sleep(Duration::from_millis(2200));

        let callback = session.control.callback();
        session.control.stop().expect("detener captura");
        callback.lock().finish().expect("finalizar vídeo");
        drop(audio);

        let size = std::fs::metadata(&path).expect("archivo creado").len();
        assert!(size > 10 * 1024, "el mp4 pesa {size} bytes");
        cleanup(&path);
    }
}
