//! Chromium browser detection, launcher-extension install and protocol policy
//! (SPEC §12).
//!
//! Detection combines the `App Paths` registry keys (HKCU/HKLM, both registry
//! views) with the well-known install locations. Only paths and registry values
//! are parsed here, so the interesting bits stay unit-testable.

use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_clipboard_manager::ClipboardExt;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

use crate::actions;

/// Fixed ID produced by the public `key` inside `extension/manifest.json`.
pub const EXTENSION_ID: &str = "ahnlnofohkmhbiifnhebkipdknmpoban";
/// Registry value written under the browser policy key.
const POLICY_VALUE: &str = "AutoLaunchProtocolsFromOrigins";

/// Where the extension lives once copied, and the marker that records its version.
const EXTENSION_FOLDER: &str = "RecortesPro\\extension";
const VERSION_MARKER: &str = ".installed-version";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserInfo {
    pub id: String,
    pub name: String,
    pub exe_path: String,
    pub extensions_url: String,
    /// Sub-key under `HKCU\Software\Policies`, `None` when the browser ignores policies.
    pub policy_path: Option<String>,
    pub policy_supported: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub browser_id: String,
    pub extension_path: String,
    pub version: String,
    /// `false` when the same manifest version was already installed.
    pub copied: bool,
}

/// Static description of one Chromium-based browser.
struct BrowserDef {
    id: &'static str,
    name: &'static str,
    exe: &'static str,
    extensions_url: &'static str,
    /// `SOFTWARE\Policies\<policy_path>`; `None` for browsers without policy support.
    policy_path: Option<&'static str>,
    /// `(environment variable, path relative to it)` fallbacks.
    hints: &'static [(&'static str, &'static str)],
}

const CHROME_HINTS: &[(&str, &str)] = &[
    ("ProgramFiles", "Google\\Chrome\\Application\\chrome.exe"),
    ("ProgramFiles(x86)", "Google\\Chrome\\Application\\chrome.exe"),
    ("LocalAppData", "Google\\Chrome\\Application\\chrome.exe"),
];
const EDGE_HINTS: &[(&str, &str)] = &[
    ("ProgramFiles(x86)", "Microsoft\\Edge\\Application\\msedge.exe"),
    ("ProgramFiles", "Microsoft\\Edge\\Application\\msedge.exe"),
    ("LocalAppData", "Microsoft\\Edge\\Application\\msedge.exe"),
];
const BRAVE_HINTS: &[(&str, &str)] = &[
    ("ProgramFiles", "BraveSoftware\\Brave-Browser\\Application\\brave.exe"),
    ("ProgramFiles(x86)", "BraveSoftware\\Brave-Browser\\Application\\brave.exe"),
    ("LocalAppData", "BraveSoftware\\Brave-Browser\\Application\\brave.exe"),
];
const OPERA_HINTS: &[(&str, &str)] = &[
    ("LocalAppData", "Programs\\Opera\\opera.exe"),
    ("ProgramFiles", "Opera\\opera.exe"),
];
const OPERA_GX_HINTS: &[(&str, &str)] = &[("LocalAppData", "Programs\\Opera GX\\opera.exe")];
const VIVALDI_HINTS: &[(&str, &str)] = &[
    ("LocalAppData", "Vivaldi\\Application\\vivaldi.exe"),
    ("ProgramFiles", "Vivaldi\\Application\\vivaldi.exe"),
];
const CHROMIUM_HINTS: &[(&str, &str)] = &[
    ("LocalAppData", "Chromium\\Application\\chrome.exe"),
    ("ProgramFiles", "Chromium\\Application\\chrome.exe"),
];

/// Chromium browsers with policy support and their documented policy roots.
const BROWSERS: &[BrowserDef] = &[
    BrowserDef {
        id: "chrome",
        name: "Google Chrome",
        exe: "chrome.exe",
        extensions_url: "chrome://extensions",
        policy_path: Some("Google\\Chrome"),
        hints: CHROME_HINTS,
    },
    BrowserDef {
        id: "edge",
        name: "Microsoft Edge",
        exe: "msedge.exe",
        extensions_url: "edge://extensions",
        policy_path: Some("Microsoft\\Edge"),
        hints: EDGE_HINTS,
    },
    BrowserDef {
        id: "brave",
        name: "Brave",
        exe: "brave.exe",
        extensions_url: "brave://extensions",
        policy_path: Some("BraveSoftware\\Brave"),
        hints: BRAVE_HINTS,
    },
    BrowserDef {
        id: "vivaldi",
        name: "Vivaldi",
        exe: "vivaldi.exe",
        extensions_url: "vivaldi://extensions",
        // Vivaldi documents no enterprise policy support.
        policy_path: None,
        hints: VIVALDI_HINTS,
    },
    BrowserDef {
        id: "opera",
        name: "Opera",
        exe: "opera.exe",
        extensions_url: "opera://extensions",
        policy_path: None,
        hints: OPERA_HINTS,
    },
    BrowserDef {
        id: "opera-gx",
        name: "Opera GX",
        exe: "opera.exe",
        extensions_url: "opera://extensions",
        policy_path: None,
        hints: OPERA_GX_HINTS,
    },
    BrowserDef {
        id: "chromium",
        name: "Chromium",
        exe: "chrome.exe",
        extensions_url: "chrome://extensions",
        policy_path: Some("Chromium"),
        hints: CHROMIUM_HINTS,
    },
];

fn find_def(id: &str) -> Option<&'static BrowserDef> {
    BROWSERS.iter().find(|def| def.id.eq_ignore_ascii_case(id))
}

/// App Paths values can arrive quoted and with stray whitespace.
fn sanitize_app_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = PathBuf::from(trimmed);
    let is_exe = path
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    if is_exe {
        Some(path)
    } else {
        None
    }
}

/// Joins an install hint with its environment root, when the root exists.
fn expand_hint(root: Option<&OsStr>, relative: &str) -> Option<PathBuf> {
    root.map(|root| PathBuf::from(root).join(relative))
}

fn pick_existing(
    candidates: impl IntoIterator<Item = PathBuf>,
    is_file: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    candidates.into_iter().find(|candidate| is_file(candidate))
}

fn registry_app_paths(exe: &str, hive: winreg::HKEY, view_prefix: &str) -> Option<PathBuf> {
    let subkey = format!(
        "SOFTWARE\\{view_prefix}Microsoft\\Windows\\CurrentVersion\\App Paths\\{exe}"
    );
    let key = RegKey::predef(hive).open_subkey(&subkey).ok()?;
    let raw: String = key.get_value("").ok()?;
    sanitize_app_path(&raw)
}

fn find_executable(def: &BrowserDef) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    for (hive, prefix) in [
        (HKEY_CURRENT_USER, ""),
        (HKEY_LOCAL_MACHINE, ""),
        (HKEY_LOCAL_MACHINE, "WOW6432Node\\"),
    ] {
        if let Some(path) = registry_app_paths(def.exe, hive, prefix) {
            candidates.push(path);
        }
    }
    for (variable, relative) in def.hints {
        if let Some(path) = expand_hint(std::env::var_os(variable).as_deref(), relative) {
            candidates.push(path);
        }
    }
    pick_existing(candidates, Path::is_file)
}

/// Browsers found on this machine, in a stable display order.
pub fn detect_browsers() -> Vec<BrowserInfo> {
    BROWSERS
        .iter()
        .filter_map(|def| {
            let exe = find_executable(def)?;
            Some(BrowserInfo {
                id: def.id.to_string(),
                name: def.name.to_string(),
                exe_path: exe.to_string_lossy().into_owned(),
                extensions_url: def.extensions_url.to_string(),
                policy_path: def.policy_path.map(str::to_string),
                policy_supported: def.policy_path.is_some(),
            })
        })
        .collect()
}

/// `AutoLaunchProtocolsFromOrigins` payload documented by the Chromium project.
///
/// Lists both the current and the legacy scheme so the browser never prompts, whether the
/// user launches from the updated extension or from one still emitting `recortes://`.
fn policy_json(extension_id: &str) -> String {
    format!(
        r#"[{{"protocol":"guino","allowed_origins":["chrome-extension://{extension_id}"]}},{{"protocol":"recortes","allowed_origins":["chrome-extension://{extension_id}"]}}]"#
    )
}

fn install_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| "no se encontró %LOCALAPPDATA%".to_string())?;
    Ok(PathBuf::from(base).join(EXTENSION_FOLDER))
}

/// Bundled resource in installed builds, repo folder during development.
fn extension_source(app: &AppHandle) -> Result<PathBuf, String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if cfg!(debug_assertions) {
        candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../extension"));
    }
    if let Ok(resource) = app.path().resolve("extension", tauri::path::BaseDirectory::Resource) {
        candidates.push(resource);
    }
    if let Ok(resource) = app.path().resource_dir() {
        candidates.push(resource.join("extension"));
    }
    candidates
        .into_iter()
        .find(|candidate| candidate.join("manifest.json").is_file())
        .ok_or_else(|| "no se encontró la carpeta de la extensión empaquetada".to_string())
}

fn read_version(dir: &Path) -> Option<String> {
    let text = fs::read_to_string(dir.join("manifest.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value.get("version")?.as_str().map(str::to_string)
}

fn copy_dir_all(source: &Path, target: &Path) -> Result<(), String> {
    fs::create_dir_all(target).map_err(|err| {
        format!("no se pudo crear {}: {err}", target.display())
    })?;
    let entries = fs::read_dir(source)
        .map_err(|err| format!("no se pudo leer {}: {err}", source.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("entrada ilegible en {}: {err}", source.display()))?;
        let destination = target.join(entry.file_name());
        let kind = entry
            .file_type()
            .map_err(|err| format!("tipo desconocido en {}: {err}", entry.path().display()))?;
        if kind.is_dir() {
            copy_dir_all(&entry.path(), &destination)?;
        } else {
            fs::copy(entry.path(), &destination).map_err(|err| {
                format!("no se pudo copiar {}: {err}", entry.path().display())
            })?;
        }
    }
    Ok(())
}

/// Launches the browser on its extensions page. Chromium may ignore `chrome://`
/// arguments and simply open a normal window; the copied path still covers the guide.
fn launch_browser(exe: &Path, url: &str) -> Result<(), String> {
    Command::new(exe)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("no se pudo abrir {}: {err}", exe.display()))
}

/// Copies the bundled extension, remembers its version and puts the path on the
/// clipboard so the user can paste it into "Cargar descomprimida".
pub fn install_extension_for(app: &AppHandle, browser_id: &str) -> Result<InstallResult, String> {
    let def = find_def(browser_id)
        .ok_or_else(|| format!("navegador desconocido: {browser_id}"))?;
    let exe = find_executable(def)
        .ok_or_else(|| format!("{} no está instalado o no se encontró su ejecutable", def.name))?;

    let source = extension_source(app)?;
    let target = install_dir()?;
    let source_version = read_version(&source).unwrap_or_else(|| "0.0.0".to_string());

    let marker = target.join(VERSION_MARKER);
    let up_to_date = target.join("manifest.json").is_file()
        && read_version(&target).as_deref() == Some(source_version.as_str())
        && fs::read_to_string(&marker).is_ok_and(|value| value.trim() == source_version);

    if !up_to_date {
        copy_dir_all(&source, &target)?;
        fs::write(&marker, &source_version)
            .map_err(|err| format!("no se pudo escribir {VERSION_MARKER}: {err}"))?;
    }

    let extension_path = target.to_string_lossy().into_owned();
    app.clipboard()
        .write_text(extension_path.clone())
        .map_err(|err| format!("no se pudo copiar la ruta al portapapeles: {err}"))?;
    launch_browser(&exe, def.extensions_url)?;

    Ok(InstallResult { browser_id: def.id.to_string(), extension_path, version: source_version, copied: !up_to_date })
}

/// Writes or removes `AutoLaunchProtocolsFromOrigins` for one browser.
pub fn apply_protocol_policy(browser_id: &str, enabled: bool) -> Result<(), String> {
    let def = find_def(browser_id)
        .ok_or_else(|| format!("navegador desconocido: {browser_id}"))?;
    let policy_path = def.policy_path.ok_or_else(|| {
        format!(
            "{} no admite políticas de empresa: acepta el aviso «Abrir guiño» una vez",
            def.name
        )
    })?;

    let subkey = format!("Software\\Policies\\{policy_path}");
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(&subkey)
        .map_err(|err| format!("no se pudo abrir HKCU\\{subkey}: {err}"))?;

    if enabled {
        key.set_value(POLICY_VALUE, &policy_json(EXTENSION_ID))
            .map_err(|err| format!("no se pudo escribir la política {POLICY_VALUE}: {err}"))
    } else {
        match key.delete_value(POLICY_VALUE) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("no se pudo quitar la política {POLICY_VALUE}: {err}")),
        }
    }
}

#[tauri::command]
pub fn list_browsers() -> Vec<BrowserInfo> {
    detect_browsers()
}

#[tauri::command]
pub fn install_extension(app: AppHandle, browser_id: String) -> Result<InstallResult, String> {
    let result = install_extension_for(&app, &browser_id)?;
    // Show the local guide when the action came from the tray or Settings.
    if app.get_webview_window("welcome").is_none() {
        if let Err(err) = actions::open_welcome(&app, Some(2)) {
            eprintln!("[browser] no se pudo abrir la guía: {err}");
        }
    }
    Ok(result)
}

#[tauri::command]
pub fn set_protocol_policy(browser_id: String, enabled: bool) -> Result<(), String> {
    apply_protocol_policy(&browser_id, enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_app_path_values() {
        assert_eq!(
            sanitize_app_path("  \"C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe\" "),
            Some(PathBuf::from("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"))
        );
        assert_eq!(sanitize_app_path("C:\\Chrome\\chrome.exe"), Some(PathBuf::from("C:\\Chrome\\chrome.exe")));
        assert_eq!(sanitize_app_path("   "), None);
        assert_eq!(sanitize_app_path("C:\\Chrome\\chrome"), None);
        assert_eq!(sanitize_app_path("C:\\Chrome\\chrome.dll"), None);
    }

    #[test]
    fn expands_hints_only_with_a_root() {
        assert_eq!(
            expand_hint(Some(OsStr::new("C:\\Program Files")), "BraveSoftware\\brave.exe"),
            Some(PathBuf::from("C:\\Program Files").join("BraveSoftware\\brave.exe"))
        );
        assert_eq!(expand_hint(None, "Vivaldi\\vivaldi.exe"), None);
    }

    #[test]
    fn first_existing_candidate_wins() {
        let candidates = vec![
            PathBuf::from("C:\\missing\\chrome.exe"),
            PathBuf::from("C:\\real\\chrome.exe"),
        ];
        let found = pick_existing(candidates, |path| path.starts_with("C:\\real"));
        assert_eq!(found, Some(PathBuf::from("C:\\real\\chrome.exe")));
        assert_eq!(pick_existing(Vec::new(), |_| true), None);
    }

    #[test]
    fn policy_payload_matches_the_documented_shape() {
        let raw = policy_json(EXTENSION_ID);
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("json válido");
        assert_eq!(parsed[0]["protocol"], "guino");
        assert_eq!(parsed[1]["protocol"], "recortes");
        assert_eq!(
            parsed[0]["allowed_origins"][0],
            format!("chrome-extension://{EXTENSION_ID}")
        );
    }

    #[test]
    fn definitions_are_consistent() {
        let ids: Vec<&str> = BROWSERS.iter().map(|def| def.id).collect();
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "ids duplicados");
        for def in BROWSERS {
            assert!(!def.hints.is_empty(), "{} sin rutas conocidas", def.id);
            assert!(def.extensions_url.contains("://extensions"));
            assert!(def.exe.to_ascii_lowercase().ends_with(".exe"));
        }
        // Policy keys follow the documented vendor roots.
        assert_eq!(find_def("chrome").and_then(|def| def.policy_path), Some("Google\\Chrome"));
        assert_eq!(find_def("edge").and_then(|def| def.policy_path), Some("Microsoft\\Edge"));
        assert_eq!(find_def("brave").and_then(|def| def.policy_path), Some("BraveSoftware\\Brave"));
        assert!(find_def("opera").is_some_and(|def| def.policy_path.is_none()));
    }

    #[test]
    fn reads_manifest_version() {
        let dir = std::env::temp_dir().join(format!("recortes-ext-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("carpeta temporal");
        fs::write(dir.join("manifest.json"), r#"{"version":"1.2.3"}"#).expect("manifest");
        assert_eq!(read_version(&dir).as_deref(), Some("1.2.3"));
        fs::write(dir.join("manifest.json"), "no json").expect("manifest inválido");
        assert_eq!(read_version(&dir), None);
        let _ = fs::remove_dir_all(&dir);
    }
}
