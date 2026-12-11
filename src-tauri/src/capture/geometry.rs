//! Pure rectangle math shared by the capture modules.
//!
//! Everything here works in physical pixels (virtual-desktop coordinates) so the
//! same helpers can clip monitor frames, window rects and overlay selections.

use image::RgbaImage;
use serde::{Deserialize, Serialize};

/// Rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    #[must_use]
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self { x, y, width, height }
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    #[must_use]
    pub fn right(self) -> i32 {
        self.x.saturating_add(i32::try_from(self.width).unwrap_or(i32::MAX))
    }

    #[must_use]
    pub fn bottom(self) -> i32 {
        self.y.saturating_add(i32::try_from(self.height).unwrap_or(i32::MAX))
    }
}

/// Intersection of two rects, or `None` when they do not overlap.
#[must_use]
pub fn intersect(rect: Rect, limit: Rect) -> Option<Rect> {
    if rect.is_empty() || limit.is_empty() {
        return None;
    }
    let left = rect.x.max(limit.x);
    let top = rect.y.max(limit.y);
    let right = rect.right().min(limit.right());
    let bottom = rect.bottom().min(limit.bottom());
    if right <= left || bottom <= top {
        return None;
    }
    Some(Rect::new(
        left,
        top,
        u32::try_from(right - left).unwrap_or(0),
        u32::try_from(bottom - top).unwrap_or(0),
    ))
}

/// True when the point lies inside the rect (half-open: right/bottom are exclusive).
#[must_use]
pub fn contains(rect: Rect, x: i32, y: i32) -> bool {
    x >= rect.x && x < rect.right() && y >= rect.y && y < rect.bottom()
}

/// Index of the first monitor containing the point.
#[must_use]
pub fn monitor_at(monitors: &[Rect], x: i32, y: i32) -> Option<usize> {
    monitors.iter().position(|rect| contains(*rect, x, y))
}

/// Bottom-right anchored placement, clamped inside the monitor.
#[must_use]
pub fn place_bottom_right(monitor: Rect, size: (u32, u32), margin: i32) -> (i32, i32) {
    let width = i32::try_from(size.0).unwrap_or(0);
    let height = i32::try_from(size.1).unwrap_or(0);
    let max_x = monitor.right() - width - margin;
    let max_y = monitor.bottom() - height - margin;
    (max_x.max(monitor.x + margin), max_y.max(monitor.y + margin))
}

/// Crops `rect` (frame-local coordinates) out of a frozen frame, clipping to its bounds.
#[must_use]
pub fn crop_frame(frame: &RgbaImage, rect: Rect) -> Option<RgbaImage> {
    let limit = Rect::new(0, 0, frame.width(), frame.height());
    let clipped = intersect(rect, limit)?;
    Some(
        image::imageops::crop_imm(frame, clipped.x as u32, clipped.y as u32, clipped.width, clipped.height)
            .to_image(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn intersect_clips_and_rejects_disjoint() {
        let limit = Rect::new(0, 0, 100, 50);
        assert_eq!(intersect(Rect::new(-10, 10, 30, 30), limit), Some(Rect::new(0, 10, 20, 30)));
        assert_eq!(intersect(Rect::new(90, 40, 40, 40), limit), Some(Rect::new(90, 40, 10, 10)));
        assert_eq!(intersect(Rect::new(200, 0, 10, 10), limit), None);
        assert_eq!(intersect(Rect::new(0, 0, 0, 10), limit), None);
    }

    #[test]
    fn contains_uses_exclusive_right_bottom() {
        let rect = Rect::new(10, 10, 10, 10);
        assert!(contains(rect, 10, 10));
        assert!(contains(rect, 19, 19));
        assert!(!contains(rect, 20, 15));
        assert!(!contains(rect, 9, 15));
    }

    #[test]
    fn monitor_at_picks_the_containing_monitor() {
        let monitors = [
            Rect::new(0, 0, 1920, 1080),
            Rect::new(-1280, 0, 1280, 1024),
            Rect::new(1920, 0, 2560, 1440),
        ];
        assert_eq!(monitor_at(&monitors, 10, 10), Some(0));
        assert_eq!(monitor_at(&monitors, -500, 100), Some(1));
        assert_eq!(monitor_at(&monitors, 2500, 900), Some(2));
        assert_eq!(monitor_at(&monitors, 2500, 2000), None);
    }

    #[test]
    fn place_bottom_right_stays_inside_the_monitor() {
        let monitor = Rect::new(0, 0, 1920, 1080);
        assert_eq!(place_bottom_right(monitor, (300, 200), 16), (1604, 864));
        // Small monitors clamp to the margin instead of going negative.
        let tiny = Rect::new(0, 0, 320, 240);
        assert_eq!(place_bottom_right(tiny, (300, 200), 16), (16, 24));
    }

    #[test]
    fn crop_frame_clips_and_preserves_pixels() {
        let mut frame = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 255]));
        frame.put_pixel(9, 9, Rgba([255, 0, 0, 255]));

        let cropped = crop_frame(&frame, Rect::new(8, 8, 8, 8)).expect("recorte válido");
        assert_eq!((cropped.width(), cropped.height()), (2, 2));
        assert_eq!(cropped.get_pixel(1, 1), &Rgba([255, 0, 0, 255]));
        assert!(crop_frame(&frame, Rect::new(20, 20, 5, 5)).is_none());
    }

    #[test]
    fn intersect_handles_edges_and_negative_origins() {
        let limit = Rect::new(0, 0, 1920, 1080);
        // Exactly on the right/bottom edge: half-open, so no overlap.
        assert_eq!(intersect(Rect::new(1920, 0, 10, 10), limit), None);
        assert_eq!(intersect(Rect::new(0, 1080, 10, 10), limit), None);
        // Touching the corner from inside is a valid 1x1-free full rect.
        assert_eq!(
            intersect(Rect::new(1910, 1070, 10, 10), limit),
            Some(Rect::new(1910, 1070, 10, 10))
        );
        // Zero-size rects never overlap, on either side.
        assert_eq!(intersect(Rect::new(0, 0, 0, 0), limit), None);
        assert_eq!(intersect(Rect::new(0, 0, 10, 10), Rect::new(0, 0, 0, 50)), None);
        // Negative-origin monitor (left of the primary one).
        let left = Rect::new(-1280, 0, 1280, 1024);
        assert_eq!(intersect(left, left), Some(left));
        assert_eq!(
            intersect(Rect::new(-1300, -10, 100, 50), left),
            Some(Rect::new(-1280, 0, 80, 40))
        );
        assert_eq!(intersect(Rect::new(10, 0, 50, 50), left), None);
    }

    #[test]
    fn place_bottom_right_on_a_negative_monitor() {
        let left = Rect::new(-1280, 0, 1280, 1024);
        assert_eq!(place_bottom_right(left, (300, 200), 16), (-316, 808));
        // A size bigger than the monitor clamps to the top-left margin.
        assert_eq!(place_bottom_right(left, (2000, 2000), 16), (-1264, 16));
    }

    #[test]
    fn crop_frame_clips_negative_and_out_of_bounds_rects() {
        let frame = RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 255]));
        let cropped = crop_frame(&frame, Rect::new(-2, -2, 4, 4)).expect("recorte parcial");
        assert_eq!((cropped.width(), cropped.height()), (2, 2));
        // Fully outside the frame (negative coords) and zero size produce nothing.
        assert!(crop_frame(&frame, Rect::new(-8, -8, 4, 4)).is_none());
        assert!(crop_frame(&frame, Rect::new(0, 0, 0, 0)).is_none());
    }
}
