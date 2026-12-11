//! Small Win32 helpers shared by the recording pipeline.

use tauri::WebviewWindow;

/// Marks a window as invisible to screen capture (Windows 10 2004+).
///
/// Used for the toolbar, the selection overlays and the recording control bar so they
/// never end up inside a recording. Failures are only logged: the recording itself
/// keeps working even when the desktop compositor refuses the affinity.
pub fn exclude_from_capture(window: &WebviewWindow) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE,
        };

        let Ok(hwnd) = window.hwnd() else {
            eprintln!("[winutil] no se pudo obtener el HWND de {}", window.label());
            return;
        };
        // SAFETY: the HWND comes from the live window this call is made for.
        if let Err(err) = unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) } {
            eprintln!("[winutil] no se pudo excluir {} de la captura: {err}", window.label());
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
}
