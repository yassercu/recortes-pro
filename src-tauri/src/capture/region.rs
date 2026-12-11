//! Per-monitor overlay windows used by region and window selection.

use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

use super::screen::MonitorInfo;
use super::CaptureError;

/// Window labels are `overlay-<monitor index>` so the page can recover its monitor.
pub const OVERLAY_PREFIX: &str = "overlay-";

#[must_use]
pub fn label_for(index: u32) -> String {
    format!("{OVERLAY_PREFIX}{index}")
}

/// Creates one hidden overlay per monitor at its physical position and size.
///
/// The page calls `overlay_ready` once the frozen frame is painted, so the user never
/// sees an empty white window flashing over the desktop.
pub fn open(app: &AppHandle, monitors: &[MonitorInfo]) -> Result<(), CaptureError> {
    for monitor in monitors {
        let label = label_for(monitor.index);
        if let Some(existing) = app.get_webview_window(&label) {
            let _ = existing.close();
        }

        let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("overlay.html".into()))
            .title("Selección — Recortes Pro")
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .shadow(false)
            .resizable(false)
            .focused(false)
            .visible(false)
            .inner_size(f64::from(monitor.rect.width), f64::from(monitor.rect.height))
            .build()
            .map_err(|err| CaptureError::Overlay(err.to_string()))?;

        // inner_size is interpreted as logical pixels; pin the physical geometry explicitly.
        window
            .set_position(PhysicalPosition::new(monitor.rect.x, monitor.rect.y))
            .map_err(|err| CaptureError::Overlay(err.to_string()))?;
        window
            .set_size(PhysicalSize::new(monitor.rect.width, monitor.rect.height))
            .map_err(|err| CaptureError::Overlay(err.to_string()))?;
        // Never let the selection overlay itself appear in a recording started from it.
        crate::winutil::exclude_from_capture(&window);
    }
    Ok(())
}

/// Reveals an overlay once its page has painted the frozen frame.
pub fn show(app: &AppHandle, index: u32) -> Result<(), CaptureError> {
    let label = label_for(index);
    let window = app
        .get_webview_window(&label)
        .ok_or_else(|| CaptureError::Overlay(format!("no existe la ventana {label}")))?;
    window.show().map_err(|err| CaptureError::Overlay(err.to_string()))
}

/// Gives keyboard focus to an overlay, working around the Win32 foreground lock.
pub fn focus(app: &AppHandle, index: u32) -> Result<(), CaptureError> {
    let label = label_for(index);
    let window = app
        .get_webview_window(&label)
        .ok_or_else(|| CaptureError::Overlay(format!("no existe la ventana {label}")))?;
    window.set_focus().map_err(|err| CaptureError::Overlay(err.to_string()))?;
    platform::force_foreground(&window);
    Ok(())
}

/// Closes every overlay window, ignoring windows that are already gone.
pub fn close_all(app: &AppHandle) {
    for (label, window) in app.webview_windows() {
        if label.starts_with(OVERLAY_PREFIX) {
            let _ = window.close();
        }
    }
}

/// True while any overlay window still exists (destruction is asynchronous).
#[must_use]
pub fn any_open(app: &AppHandle) -> bool {
    app.webview_windows()
        .into_iter()
        .any(|(label, _)| label.starts_with(OVERLAY_PREFIX))
}

/// Brings an existing overlay forward when the user repeats the capture gesture.
pub fn focus_any(app: &AppHandle) {
    let mut overlays: Vec<_> = app
        .webview_windows()
        .into_iter()
        .filter(|(label, _)| label.starts_with(OVERLAY_PREFIX))
        .collect();
    overlays.sort_by(|left, right| left.0.cmp(&right.0));
    if let Some((_, window)) = overlays.into_iter().next() {
        let _ = window.set_focus();
        platform::force_foreground(&window);
    }
}

#[cfg(windows)]
mod platform {
    use tauri::WebviewWindow;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
    };

    /// `SetForegroundWindow` is ignored when the caller is not the foreground process,
    /// which is exactly our case right after hiding the toolbar. Attaching to the current
    /// foreground input queue restores the permission for this call.
    pub fn force_foreground(window: &WebviewWindow) {
        let Ok(hwnd) = window.hwnd() else {
            return;
        };
        unsafe {
            let foreground = GetForegroundWindow();
            if foreground.0 == hwnd.0 {
                return;
            }
            let foreground_thread = GetWindowThreadProcessId(foreground, None);
            let current_thread = GetCurrentThreadId();
            let attached = foreground_thread != 0
                && foreground_thread != current_thread
                && AttachThreadInput(current_thread, foreground_thread, true).as_bool();
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            if attached {
                let _ = AttachThreadInput(current_thread, foreground_thread, false);
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use tauri::WebviewWindow;

    pub fn force_foreground(_window: &WebviewWindow) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_labels_are_stable() {
        assert_eq!(label_for(0), "overlay-0");
        assert_eq!(label_for(3), "overlay-3");
    }
}
