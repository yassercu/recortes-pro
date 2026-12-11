//! Top-level window enumeration, hit-testing and crop composition for "window" mode.

use image::RgbaImage;
use serde::Serialize;
use xcap::Window;

use super::geometry::{self, Rect};

/// A visible top-level window the user can pick.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    pub id: u32,
    pub title: String,
    pub app_name: String,
    pub rect: Rect,
}

/// Visible top-level windows ordered front-most first.
///
/// `xcap` walks `EnumWindows`, which on Windows starts at the top of the z-order.
/// Windows owned by this process (toolbar, already-closed overlays) are skipped so
/// the overlay never highlights itself.
#[must_use]
pub fn list_visible() -> Vec<WindowInfo> {
    let own_pid = std::process::id();
    let Ok(windows) = Window::all() else {
        return Vec::new();
    };

    windows
        .iter()
        .filter_map(|window| {
            if window.pid().ok()? == own_pid {
                return None;
            }
            if window.is_minimized().unwrap_or(true) {
                return None;
            }
            let rect = Rect::new(
                window.x().ok()?,
                window.y().ok()?,
                window.width().ok()?,
                window.height().ok()?,
            );
            if rect.is_empty() {
                return None;
            }
            let title = window.title().unwrap_or_default();
            let app_name = window.app_name().unwrap_or_default();
            if title.is_empty() && app_name.is_empty() {
                return None;
            }
            Some(WindowInfo { id: window.id().unwrap_or(0), title, app_name, rect })
        })
        .collect()
}

/// Front-most window containing the point.
#[must_use]
pub fn hit_test(windows: &[WindowInfo], x: i32, y: i32) -> Option<&WindowInfo> {
    windows.iter().find(|window| geometry::contains(window.rect, x, y))
}

/// Composites `target` (absolute physical rect) out of frozen monitor frames.
///
/// Windows can span monitors, so the crop is assembled from every overlapping frame
/// instead of relying on the monitor where the click happened.
#[must_use]
pub fn compose(frames: &[(Rect, &RgbaImage)], target: Rect) -> Option<RgbaImage> {
    if target.is_empty() {
        return None;
    }
    let mut canvas = RgbaImage::from_pixel(target.width, target.height, image::Rgba([0, 0, 0, 0]));
    let mut painted = false;

    for (rect, image) in frames.iter().copied() {
        let Some(overlap) = geometry::intersect(target, rect) else {
            continue;
        };
        let source_x = u32::try_from(overlap.x - rect.x).unwrap_or(0);
        let source_y = u32::try_from(overlap.y - rect.y).unwrap_or(0);
        let clipped = geometry::intersect(
            Rect::new(source_x as i32, source_y as i32, overlap.width, overlap.height),
            Rect::new(0, 0, image.width(), image.height()),
        );
        let Some(clipped) = clipped else {
            continue;
        };
        let sub = image::imageops::crop_imm(
            image,
            clipped.x as u32,
            clipped.y as u32,
            clipped.width,
            clipped.height,
        )
        .to_image();
        let dest_x = i64::from(rect.x - target.x + clipped.x);
        let dest_y = i64::from(rect.y - target.y + clipped.y);
        image::imageops::overlay(&mut canvas, &sub, dest_x, dest_y);
        painted = true;
    }

    painted.then_some(canvas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn window(id: u32, rect: Rect) -> WindowInfo {
        WindowInfo {
            id,
            title: format!("Ventana {id}"),
            app_name: "test.exe".into(),
            rect,
        }
    }

    #[test]
    fn hit_test_returns_the_front_most_window() {
        let windows = [
            window(1, Rect::new(0, 0, 100, 100)),
            window(2, Rect::new(50, 50, 100, 100)),
        ];
        assert_eq!(hit_test(&windows, 60, 60).map(|w| w.id), Some(1));
        assert_eq!(hit_test(&windows, 120, 120).map(|w| w.id), Some(2));
        assert!(hit_test(&windows, 500, 500).is_none());
    }

    #[test]
    fn compose_joins_frames_across_monitors() {
        let left = RgbaImage::from_pixel(10, 10, Rgba([255, 0, 0, 255]));
        let right = RgbaImage::from_pixel(10, 10, Rgba([0, 255, 0, 255]));
        let frames = [
            (Rect::new(0, 0, 10, 10), &left),
            (Rect::new(10, 0, 10, 10), &right),
        ];

        let image = compose(&frames, Rect::new(5, 0, 10, 10)).expect("recorte de ventana");
        assert_eq!((image.width(), image.height()), (10, 10));
        assert_eq!(image.get_pixel(0, 0), &Rgba([255, 0, 0, 255]));
        assert_eq!(image.get_pixel(9, 9), &Rgba([0, 255, 0, 255]));
    }

    #[test]
    fn compose_outside_every_frame_is_none() {
        let left = RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 255]));
        let frames = [(Rect::new(0, 0, 4, 4), &left)];
        assert!(compose(&frames, Rect::new(100, 100, 10, 10)).is_none());
        assert!(compose(&frames, Rect::new(0, 0, 0, 0)).is_none());
    }
}
