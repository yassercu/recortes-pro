//! Floating recording control bar (`recbar`): timer, pause, stop and cancel.

use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

use crate::capture::geometry::Rect;
use crate::winutil;
use crate::record::video::Target;

/// Window label, shared with `recbar.ts`.
pub const LABEL: &str = "recbar";
/// Bar size in physical pixels (the page is responsive inside these bounds).
pub const SIZE: (u32, u32) = (260, 44);
/// Gap between the monitor edge and the bar.
const MARGIN: i32 = 12;
/// Distance kept from the recorded region when it would overlap.
const REGION_GAP: i32 = 10;

/// Places the bar at the top centre of `monitor`, pushed out of `region` when possible.
#[must_use]
pub fn place(monitor: Rect, region: Rect) -> (i32, i32) {
    let width = i32::try_from(SIZE.0).unwrap_or(260);
    let height = i32::try_from(SIZE.1).unwrap_or(44);
    let centred = monitor.x + (i32::try_from(monitor.width).unwrap_or(0) - width) / 2;
    let mut x = centred;
    let mut y = monitor.y + MARGIN;

    let bar = Rect::new(x, y, SIZE.0, SIZE.1);
    if crate::capture::geometry::intersect(bar, region).is_some() {
        let below = region.bottom() + REGION_GAP;
        if below + height <= monitor.bottom() - MARGIN {
            y = below;
        } else {
            // No room under the region: park the bar in the top-left corner.
            x = monitor.x + MARGIN;
            y = monitor.y + MARGIN;
        }
    }

    let max_x = monitor.x + i32::try_from(monitor.width).unwrap_or(width) - width - MARGIN;
    let max_y = monitor.y + i32::try_from(monitor.height).unwrap_or(height) - height - MARGIN;
    (x.clamp(monitor.x + MARGIN, max_x.max(monitor.x)), y.clamp(monitor.y + MARGIN, max_y.max(monitor.y)))
}

/// Monitor rect of a target, resolved from the capturing window geometry.
#[must_use]
pub fn monitor_of(app: &AppHandle, target: Target) -> Rect {
    let fallback = Rect::new(0, 0, 1920, 1080);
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
    let (width, height) = target.source_size();
    monitors
        .iter()
        .find(|rect| rect.width == width && rect.height == height)
        .copied()
        .or_else(|| {
            usize::try_from(target.monitor_index())
                .ok()
                .and_then(|index| monitors.get(index).copied())
        })
        .unwrap_or(fallback)
}

/// Opens (or repositions) the control bar for the active recording.
///
/// `region` is monitor-local; it is translated to absolute coordinates so the overlap
/// check works the same on secondary monitors.
pub fn open(app: &AppHandle, target: Target, region: Rect) -> Result<(), String> {
    let monitor = monitor_of(app, target);
    let absolute = Rect::new(
        monitor.x + region.x,
        monitor.y + region.y,
        region.width,
        region.height,
    );
    let (x, y) = place(monitor, absolute);

    let window = match app.get_webview_window(LABEL) {
        Some(window) => window,
        None => {
            let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("recbar.html".into()))
                .title("Grabando — Recortes Pro")
                .inner_size(f64::from(SIZE.0), f64::from(SIZE.1))
                .decorations(false)
                .transparent(true)
                .always_on_top(true)
                .skip_taskbar(true)
                .shadow(false)
                .resizable(false)
                .focused(false)
                .visible(false)
                .build()
                .map_err(|err| format!("no se pudo crear la barra de grabación: {err}"))?;
            let _ = window.set_position(PhysicalPosition::new(x, y));
            let _ = window.set_size(PhysicalSize::new(SIZE.0, SIZE.1));
            winutil::exclude_from_capture(&window);
            window
        }
    };

    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|err| err.to_string())?;
    window.show().map_err(|err| err.to_string())?;
    Ok(())
}

/// Hides and destroys the bar; safe when it does not exist.
pub fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_sits_top_centre_outside_the_region() {
        let monitor = Rect::new(0, 0, 1920, 1080);
        let (x, y) = place(monitor, Rect::new(0, 0, 1920, 1080));
        assert_eq!((x, y), (12, 12));

        let (x, y) = place(monitor, Rect::new(0, 120, 1920, 400));
        assert_eq!(x, (1920 - 260) / 2);
        assert_eq!(y, 12);

        let (x, y) = place(monitor, Rect::new(0, 0, 1920, 400));
        assert_eq!(x, (1920 - 260) / 2);
        assert_eq!(y, 410);
    }

    #[test]
    fn bar_falls_back_to_the_corner_when_the_region_fills_the_monitor() {
        let monitor = Rect::new(0, 0, 1280, 720);
        let (x, y) = place(monitor, Rect::new(0, 0, 1280, 700));
        assert_eq!((x, y), (12, 12));
    }
}
