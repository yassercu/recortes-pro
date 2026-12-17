//! Persisted user settings (SPEC §9) backed by `tauri-plugin-store`.

use std::env;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tauri_plugin_store::StoreExt;

/// Store file name inside the app data directory.
pub const STORE_FILE: &str = "settings.json";
/// Key holding the whole [`Settings`] value.
const STORE_KEY: &str = "settings";
/// Default accent from the brand palette.
pub const DEFAULT_ACCENT: &str = "#C9F458";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    Png,
    Jpg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioMode {
    None,
    System,
    Microphone,
    Both,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub hotkey_show_toolbar: String,
    pub hotkey_capture_region: String,
    pub hotkey_capture_window: String,
    pub hotkey_capture_fullscreen: String,
    pub hotkey_toggle_recording: String,
    pub hotkey_stop_recording: String,
    pub save_folder: String,
    pub filename_template: String,
    pub image_format: ImageFormat,
    pub copy_to_clipboard: bool,
    pub show_thumbnail: bool,
    pub play_sound: bool,
    pub autostart: bool,
    /// Opt-in: also bind Print Screen to region capture (replaces the Windows shortcut).
    pub replace_print_screen: bool,
    /// Fullscreen captures stitch every monitor instead of using the one under the cursor.
    pub fullscreen_all_monitors: bool,
    pub default_audio_mode: AudioMode,
    pub fps: u32,
    pub accent_color: String,
    pub first_run_done: bool,
}

fn default_save_folder() -> String {
    let home = env::var_os("USERPROFILE").map_or_else(|| PathBuf::from("."), PathBuf::from);
    home.join("Pictures").join("guiño").to_string_lossy().into_owned()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey_show_toolbar: "Ctrl+Alt+S".into(),
            hotkey_capture_region: "Ctrl+Alt+C".into(),
            hotkey_capture_window: "Ctrl+Alt+V".into(),
            hotkey_capture_fullscreen: "Ctrl+Alt+T".into(),
            hotkey_toggle_recording: "Ctrl+Alt+G".into(),
            hotkey_stop_recording: "Ctrl+Alt+P".into(),
            save_folder: default_save_folder(),
            filename_template: "Captura_{yyyy}-{MM}-{dd}_{HH}{mm}{ss}".into(),
            image_format: ImageFormat::Png,
            copy_to_clipboard: true,
            show_thumbnail: true,
            play_sound: true,
            autostart: false,
            replace_print_screen: false,
            fullscreen_all_monitors: false,
            default_audio_mode: AudioMode::None,
            fps: 30,
            accent_color: DEFAULT_ACCENT.into(),
            first_run_done: false,
        }
    }
}

impl Settings {
    /// Clamps values that would break the app if edited by hand.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        let defaults = Self::default();
        self.fps = self.fps.clamp(15, 120);
        if !is_hex_color(&self.accent_color) {
            self.accent_color = defaults.accent_color;
        }
        if self.filename_template.trim().is_empty() {
            self.filename_template = defaults.filename_template;
        }
        if self.save_folder.trim().is_empty() {
            self.save_folder = defaults.save_folder;
        }
        self.save_folder = self.save_folder.trim().to_string();
        self.filename_template = self.filename_template.trim().to_string();
        for hotkey in [
            &mut self.hotkey_show_toolbar,
            &mut self.hotkey_capture_region,
            &mut self.hotkey_capture_window,
            &mut self.hotkey_capture_fullscreen,
            &mut self.hotkey_toggle_recording,
            &mut self.hotkey_stop_recording,
        ] {
            *hotkey = hotkey.trim().to_string();
        }
        // A blank hotkey would register nothing and silently disable its action.
        let hotkey_defaults = [
            (defaults.hotkey_show_toolbar, &mut self.hotkey_show_toolbar),
            (defaults.hotkey_capture_region, &mut self.hotkey_capture_region),
            (defaults.hotkey_capture_window, &mut self.hotkey_capture_window),
            (defaults.hotkey_capture_fullscreen, &mut self.hotkey_capture_fullscreen),
            (defaults.hotkey_toggle_recording, &mut self.hotkey_toggle_recording),
            (defaults.hotkey_stop_recording, &mut self.hotkey_stop_recording),
        ];
        for (fallback, hotkey) in hotkey_defaults {
            if hotkey.is_empty() {
                *hotkey = fallback;
            }
        }
        self
    }

    /// Rewrites the 0.1.2 default hotkeys with the Spanish-mnemonic set from 0.1.3.
    ///
    /// Only runs when *all five* old defaults are untouched, so a user who customised any
    /// of them keeps their own combinations. The stop key needs no migration: it is a new
    /// field and `#[serde(default)]` already filled it from [`Default`].
    fn migrate_hotkeys(&mut self) {
        const OLD_DEFAULTS: [&str; 5] =
            ["Ctrl+Alt+S", "Ctrl+Alt+R", "Ctrl+Alt+W", "Ctrl+Alt+F", "Ctrl+Alt+V"];
        let current = [
            self.hotkey_show_toolbar.as_str(),
            self.hotkey_capture_region.as_str(),
            self.hotkey_capture_window.as_str(),
            self.hotkey_capture_fullscreen.as_str(),
            self.hotkey_toggle_recording.as_str(),
        ];
        if current != OLD_DEFAULTS {
            return;
        }
        let defaults = Self::default();
        self.hotkey_capture_region = defaults.hotkey_capture_region;
        self.hotkey_capture_window = defaults.hotkey_capture_window;
        self.hotkey_capture_fullscreen = defaults.hotkey_capture_fullscreen;
        self.hotkey_toggle_recording = defaults.hotkey_toggle_recording;
    }
}

fn is_hex_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7
        && bytes[0] == b'#'
        && bytes[1..].iter().all(u8::is_ascii_hexdigit)
}

/// Loads settings, falling back to defaults when the store is missing or corrupt.
pub fn load(app: &AppHandle) -> Result<Settings, String> {
    let store = app.store(STORE_FILE).map_err(|err| err.to_string())?;
    let mut settings = match store.get(STORE_KEY) {
        Some(value) => serde_json::from_value(value.clone()).unwrap_or_else(|err| {
            eprintln!("[settings] settings.json inválido, se usan los valores por defecto: {err}");
            Settings::default()
        }),
        None => Settings::default(),
    };
    settings.migrate_hotkeys();
    Ok(settings.sanitized())
}

/// Persists settings and returns the sanitized value written to disk.
pub fn save(app: &AppHandle, settings: &Settings) -> Result<Settings, String> {
    let sanitized = settings.clone().sanitized();
    let store = app.store(STORE_FILE).map_err(|err| err.to_string())?;
    let value = serde_json::to_value(&sanitized).map_err(|err| err.to_string())?;
    store.set(STORE_KEY, value);
    store.save().map_err(|err| err.to_string())?;
    Ok(sanitized)
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> Result<Settings, String> {
    load(&app)
}

#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> Result<Settings, String> {
    let saved = save(&app, &settings)?;
    if let Err(err) = crate::shortcuts::register_all(&app, &saved) {
        // Hotkeys failing (already taken by another app) must not lose the settings.
        eprintln!("[shortcuts] {err}");
    }
    if let Err(err) = crate::snipping_key::apply(&app, &saved) {
        eprintln!("[snipping-key] {err}");
    }
    if let Err(err) = crate::apply_autostart(&app, saved.autostart) {
        eprintln!("[autostart] {err}");
    }
    // Tray labels and tooltip quote the hotkeys, so they follow the save too.
    crate::tray::refresh(&app, &saved);
    // Let the toolbar pick up hotkey/accent changes immediately.
    if let Err(err) = app.emit("settings-changed", &saved) {
        eprintln!("[settings] no se pudo notificar el cambio: {err}");
    }
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_spec() {
        let settings = Settings::default();
        assert_eq!(settings.hotkey_show_toolbar, "Ctrl+Alt+S");
        assert_eq!(settings.hotkey_capture_region, "Ctrl+Alt+C");
        assert_eq!(settings.hotkey_capture_window, "Ctrl+Alt+V");
        assert_eq!(settings.hotkey_capture_fullscreen, "Ctrl+Alt+T");
        assert_eq!(settings.hotkey_toggle_recording, "Ctrl+Alt+G");
        assert_eq!(settings.hotkey_stop_recording, "Ctrl+Alt+P");
        assert_eq!(settings.fps, 30);
        assert_eq!(settings.image_format, ImageFormat::Png);
        assert!(settings.copy_to_clipboard);
        assert!(!settings.first_run_done);
        assert!(settings.save_folder.ends_with("Pictures\\guiño"));
        assert_eq!(settings.filename_template, "Captura_{yyyy}-{MM}-{dd}_{HH}{mm}{ss}");
    }

    #[test]
    fn serde_uses_camel_case_fields() {
        let json = serde_json::to_value(Settings::default()).expect("serializa");
        assert!(json.get("saveFolder").is_some());
        assert!(json.get("defaultAudioMode").is_some());
        assert_eq!(json["imageFormat"], serde_json::json!("png"));
    }

    #[test]
    fn partial_json_falls_back_to_defaults() {
        let settings: Settings =
            serde_json::from_str(r#"{"fps": 60}"#).expect("deserializa parcial");
        assert_eq!(settings.fps, 60);
        assert_eq!(settings.hotkey_show_toolbar, "Ctrl+Alt+S");
    }

    #[test]
    fn sanitize_clamps_and_repairs() {
        let settings = Settings {
            fps: 500,
            accent_color: "lime".into(),
            save_folder: "   ".into(),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(settings.fps, 120);
        assert_eq!(settings.accent_color, DEFAULT_ACCENT);
        assert!(settings.save_folder.ends_with("guiño"));
    }

    #[test]
    fn empty_json_deserializes_to_full_defaults() {
        let settings: Settings = serde_json::from_str("{}").expect("json vacío");
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn unknown_and_snake_case_fields_are_ignored() {
        let settings: Settings = serde_json::from_str(
            r#"{"fps": 60, "alienField": {"nested": [1, 2]}, "hotkey_show_toolbar": "Ctrl+Alt+Q"}"#,
        )
        .expect("campos desconocidos ignorados");
        assert_eq!(settings.fps, 60);
        // camelCase is the wire format, so the snake_case key lands on the default.
        assert_eq!(settings.hotkey_show_toolbar, "Ctrl+Alt+S");
    }

    #[test]
    fn invalid_enum_and_numeric_values_fail_to_deserialize() {
        assert!(serde_json::from_str::<Settings>(r#"{"imageFormat": "gif"}"#).is_err());
        assert!(serde_json::from_str::<Settings>(r#"{"defaultAudioMode": "surround"}"#).is_err());
        assert!(serde_json::from_str::<Settings>(r#"{"fps": "fast"}"#).is_err());
        assert!(serde_json::from_str::<Settings>(r#"{"copyToClipboard": "yes"}"#).is_err());
        // Corrupt JSON is what `load()` catches to fall back to defaults.
        assert!(serde_json::from_str::<Settings>("{not json").is_err());
    }

    #[test]
    fn sanitize_repairs_blank_templates_and_trims_hotkeys() {
        let settings = Settings {
            filename_template: "   ".into(),
            hotkey_capture_region: "  Ctrl+Alt+C  ".into(),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(settings.filename_template, Settings::default().filename_template);
        assert_eq!(settings.hotkey_capture_region, "Ctrl+Alt+C");
    }

    /// An empty hotkey after trimming leaves the action without any shortcut:
    /// `register_all()` only logs the failure, so the user cannot trigger it.
    #[test]
    fn blank_hotkeys_fall_back_to_defaults() {
        let settings = Settings {
            hotkey_show_toolbar: "".into(),
            hotkey_capture_region: "   ".into(),
            hotkey_stop_recording: "".into(),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(settings.hotkey_show_toolbar, "Ctrl+Alt+S");
        assert_eq!(settings.hotkey_capture_region, "Ctrl+Alt+C");
        assert_eq!(settings.hotkey_stop_recording, "Ctrl+Alt+P");
    }

    /// Settings written by 0.1.2: no `hotkeyStopRecording` key, old default combos.
    const OLD_DEFAULTS_JSON: &str = r#"{
        "hotkeyShowToolbar": "Ctrl+Alt+S",
        "hotkeyCaptureRegion": "Ctrl+Alt+R",
        "hotkeyCaptureWindow": "Ctrl+Alt+W",
        "hotkeyCaptureFullscreen": "Ctrl+Alt+F",
        "hotkeyToggleRecording": "Ctrl+Alt+V",
        "fps": 60
    }"#;

    #[test]
    fn json_without_stop_field_uses_default_stop_hotkey() {
        let settings: Settings = serde_json::from_str(OLD_DEFAULTS_JSON).expect("deserializa");
        assert_eq!(settings.hotkey_stop_recording, "Ctrl+Alt+P");
        assert_eq!(settings.fps, 60);
    }

    #[test]
    fn old_default_hotkeys_migrate_to_the_new_set() {
        let mut settings: Settings = serde_json::from_str(OLD_DEFAULTS_JSON).expect("deserializa");
        settings.migrate_hotkeys();
        assert_eq!(settings.hotkey_show_toolbar, "Ctrl+Alt+S");
        assert_eq!(settings.hotkey_capture_region, "Ctrl+Alt+C");
        assert_eq!(settings.hotkey_capture_window, "Ctrl+Alt+V");
        assert_eq!(settings.hotkey_capture_fullscreen, "Ctrl+Alt+T");
        assert_eq!(settings.hotkey_toggle_recording, "Ctrl+Alt+G");
        assert_eq!(settings.hotkey_stop_recording, "Ctrl+Alt+P");
        // Unrelated values survive the migration.
        assert_eq!(settings.fps, 60);
    }

    #[test]
    fn migrated_settings_are_stable_and_not_reapplied() {
        // A second pass must not touch anything: the set no longer matches the old one.
        let mut settings = Settings::default();
        let before = settings.clone();
        settings.migrate_hotkeys();
        assert_eq!(settings, before);
    }

    #[test]
    fn customised_hotkeys_are_left_untouched_by_migration() {
        let mut settings = Settings {
            hotkey_capture_region: "Ctrl+Alt+9".into(),
            hotkey_toggle_recording: "Ctrl+Shift+G".into(),
            ..Settings::default()
        };
        settings.migrate_hotkeys();
        assert_eq!(settings.hotkey_capture_region, "Ctrl+Alt+9");
        assert_eq!(settings.hotkey_toggle_recording, "Ctrl+Shift+G");
        // The rest of the set is not partially rewritten either.
        assert_eq!(settings.hotkey_capture_window, "Ctrl+Alt+V");
        assert_eq!(settings.hotkey_capture_fullscreen, "Ctrl+Alt+T");
    }

    #[test]
    fn print_screen_replacement_is_opt_in() {
        // Settings written before this field existed must not enable it.
        let settings: Settings = serde_json::from_str(r#"{"fps": 60}"#).expect("deserializa");
        assert!(!settings.replace_print_screen);
        let json = serde_json::to_value(Settings::default()).expect("serializa");
        assert_eq!(json["replacePrintScreen"], serde_json::json!(false));
    }

    #[test]
    fn print_screen_replacement_round_trips_and_survives_sanitizing() {
        let settings = Settings { replace_print_screen: true, ..Settings::default() };
        let json = serde_json::to_value(&settings).expect("serializa");
        assert_eq!(json["replacePrintScreen"], serde_json::json!(true));
        let back: Settings = serde_json::from_value(json).expect("deserializa");
        assert_eq!(back, settings);
        assert!(settings.sanitized().replace_print_screen);
    }

    #[test]
    fn sanitize_clamps_fps_to_the_lower_bound() {
        let settings = Settings { fps: 0, ..Settings::default() }.sanitized();
        assert_eq!(settings.fps, 15);
        let settings = Settings { fps: 16, ..Settings::default() }.sanitized();
        assert_eq!(settings.fps, 16);
    }
}
