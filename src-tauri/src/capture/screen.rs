//! Monitor enumeration and still capture through `xcap` (SPEC §2).

use image::RgbaImage;
use serde::Serialize;
use xcap::Monitor;

use super::geometry::{self, Rect};
use super::CaptureError;

/// Monitor metadata exposed to the overlay pages.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub index: u32,
    pub name: String,
    pub rect: Rect,
    pub scale_factor: f32,
    pub is_primary: bool,
}

/// A frozen frame plus the monitor it belongs to.
#[derive(Debug, Clone)]
pub struct MonitorFrame {
    pub info: MonitorInfo,
    pub image: RgbaImage,
}

/// Captures every monitor once, preserving their virtual-desktop coordinates.
pub fn capture_all() -> Result<Vec<MonitorFrame>, CaptureError> {
    let monitors = Monitor::all()?;
    if monitors.is_empty() {
        return Err(CaptureError::NoMonitors);
    }
    let mut frames = Vec::with_capacity(monitors.len());
    for (position, monitor) in monitors.iter().enumerate() {
        let index = u32::try_from(position).unwrap_or(u32::MAX);
        let info = MonitorInfo {
            index,
            name: monitor
                .friendly_name()
                .unwrap_or_else(|_| format!("Monitor {}", index + 1)),
            rect: Rect::new(monitor.x()?, monitor.y()?, monitor.width()?, monitor.height()?),
            scale_factor: monitor.scale_factor()?,
            is_primary: monitor.is_primary()?,
        };
        frames.push(MonitorFrame { info, image: monitor.capture_image()? });
    }
    Ok(frames)
}

/// Stitches every frame into one virtual-desktop image (used by "all monitors" mode).
pub fn stitch(frames: &[MonitorFrame]) -> Result<RgbaImage, CaptureError> {
    if frames.is_empty() {
        return Err(CaptureError::NoMonitors);
    }
    let left = frames.iter().map(|frame| frame.info.rect.x).min().unwrap_or(0);
    let top = frames.iter().map(|frame| frame.info.rect.y).min().unwrap_or(0);
    let right = frames.iter().map(|frame| frame.info.rect.right()).max().unwrap_or(0);
    let bottom = frames.iter().map(|frame| frame.info.rect.bottom()).max().unwrap_or(0);

    let width = u32::try_from(right - left).map_err(|_| CaptureError::NoMonitors)?;
    let height = u32::try_from(bottom - top).map_err(|_| CaptureError::NoMonitors)?;
    if width == 0 || height == 0 {
        return Err(CaptureError::NoMonitors);
    }

    let mut canvas = RgbaImage::from_pixel(width, height, image::Rgba([0, 0, 0, 0]));
    for frame in frames {
        let offset_x = i64::from(frame.info.rect.x - left);
        let offset_y = i64::from(frame.info.rect.y - top);
        image::imageops::overlay(&mut canvas, &frame.image, offset_x, offset_y);
    }
    Ok(canvas)
}

/// Frame belonging to the monitor that contains the point, falling back to the primary one.
#[must_use]
pub fn frame_at(frames: &[MonitorFrame], point: Option<(i32, i32)>) -> Option<&MonitorFrame> {
    if let Some((x, y)) = point {
        let rects: Vec<Rect> = frames.iter().map(|frame| frame.info.rect).collect();
        if let Some(index) = geometry::monitor_at(&rects, x, y) {
            return frames.get(index);
        }
    }
    frames
        .iter()
        .find(|frame| frame.info.is_primary)
        .or_else(|| frames.first())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn frame(index: u32, rect: Rect, color: [u8; 4]) -> MonitorFrame {
        MonitorFrame {
            info: MonitorInfo {
                index,
                name: format!("Monitor {index}"),
                rect,
                scale_factor: 1.0,
                is_primary: index == 0,
            },
            image: RgbaImage::from_pixel(rect.width, rect.height, Rgba(color)),
        }
    }

    #[test]
    fn stitch_places_frames_on_virtual_desktop_coordinates() {
        let frames = [
            frame(0, Rect::new(0, 0, 10, 10), [255, 0, 0, 255]),
            frame(1, Rect::new(-5, 0, 5, 10), [0, 0, 255, 255]),
        ];
        let canvas = stitch(&frames).expect("composición");
        assert_eq!((canvas.width(), canvas.height()), (15, 10));
        assert_eq!(canvas.get_pixel(0, 0), &Rgba([0, 0, 255, 255]));
        assert_eq!(canvas.get_pixel(14, 9), &Rgba([255, 0, 0, 255]));
    }

    #[test]
    fn frame_at_prefers_the_monitor_under_the_point() {
        let frames = [
            frame(0, Rect::new(0, 0, 10, 10), [255, 0, 0, 255]),
            frame(1, Rect::new(10, 0, 10, 10), [0, 255, 0, 255]),
        ];
        assert_eq!(frame_at(&frames, Some((15, 5))).map(|f| f.info.index), Some(1));
        assert_eq!(frame_at(&frames, Some((500, 500))).map(|f| f.info.index), Some(0));
        assert_eq!(frame_at(&frames, None).map(|f| f.info.index), Some(0));
    }

    /// Headless-ish smoke test: needs a real desktop session, so it is ignored by default.
    /// Run with `cargo test -- --ignored` on a machine with a display.
    #[test]
    #[ignore = "requiere una sesión de escritorio con al menos un monitor"]
    fn captures_primary_monitor() {
        let frames = capture_all().expect("captura de monitores");
        let primary = frames
            .iter()
            .find(|frame| frame.info.is_primary)
            .expect("monitor primario");
        assert!(primary.image.width() > 0, "ancho de la captura");
        assert!(primary.image.height() > 0, "alto de la captura");
        assert!(!primary.image.as_raw().is_empty(), "pixeles capturados");
    }
}
