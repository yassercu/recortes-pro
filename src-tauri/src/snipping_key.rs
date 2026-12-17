//! Keeps Windows' "Use the Print Screen key to open screen snipping" switch in line with
//! the "Usar Impr Pant para capturar" setting.
//!
//! Only `HKCU\Control Panel\Keyboard` is written. The value found before guiño changed it
//! is kept in the settings store, so it can be restored even after a restart.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_store::StoreExt;

use crate::settings::{Settings, STORE_FILE};
use crate::shortcuts;

/// Store key holding the original [`RegValue`]; absent while guiño has not changed the switch.
const STORE_KEY: &str = "printScreenSnippingOriginal";
#[cfg(windows)]
const KEYBOARD_SUBKEY: &str = r"Control Panel\Keyboard";
#[cfg(windows)]
const VALUE_NAME: &str = "PrintScreenKeyForSnippingEnabled";

/// Shown when guiño cannot switch the Windows key off.
pub const DISABLE_WARNING: &str = "No se pudo desactivar la tecla Impr Pant de Windows. Desactívala en Configuración de Windows > Accesibilidad > Teclado > «Usar la tecla Impr Pant para abrir la captura de pantalla».";
/// Shown when guiño cannot give the Windows key back.
pub const RESTORE_WARNING: &str = "No se pudo restaurar la tecla Impr Pant de Windows. Vuelve a activarla en Configuración de Windows > Accesibilidad > Teclado > «Usar la tecla Impr Pant para abrir la captura de pantalla».";

/// Value of `PrintScreenKeyForSnippingEnabled` as it was read from the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RegValue {
    /// The value did not exist before guiño touched it.
    Absent,
    Dword(u32),
}

/// Registry write needed to put a value back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegOp {
    Delete,
    Set(u32),
}

/// Operation that restores `original`.
#[must_use]
pub fn restore_op(original: RegValue) -> RegOp {
    match original {
        RegValue::Absent => RegOp::Delete,
        RegValue::Dword(value) => RegOp::Set(value),
    }
}

/// Operation that undoes a stored original. `None` when guiño never changed the switch,
/// so a disabled setting never writes to the registry.
#[must_use]
pub fn disable_plan(stored: Option<RegValue>) -> Option<RegOp> {
    stored.map(restore_op)
}

/// What turning the Windows override on requires.
#[derive(Debug, PartialEq, Eq)]
pub struct EnablePlan {
    pub original_to_store: Option<RegValue>,
    pub write_zero: bool,
}

/// Writes 0 and remembers the original, but never replaces an original already stored:
/// Windows may have switched the key back on (for example after an update).
#[must_use]
pub fn enable_plan(stored: Option<RegValue>, current: RegValue) -> EnablePlan {
    EnablePlan {
        original_to_store: stored.is_none().then_some(current),
        write_zero: current != RegValue::Dword(0),
    }
}

/// Warning state of the last sync, read by the Settings page.
#[derive(Default)]
pub struct SnippingKeyState(Mutex<Option<String>>);

/// Brings the Windows switch in line with the saved setting and the Print Screen
/// registration result. Failures are stored as the warning shown in Settings; the
/// settings themselves are already saved by the time this runs.
pub fn apply(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let registered = shortcuts::print_screen_registered(app)?;
    let warning = sync(app, settings.replace_print_screen && registered).err();
    let state = app.state::<SnippingKeyState>();
    let mut slot = state
        .0
        .lock()
        .map_err(|_| "estado de Impr Pant bloqueado".to_string())?;
    *slot = warning;
    Ok(())
}

/// Warning from the last sync, if the Windows switch could not be changed.
pub fn warning(app: &AppHandle) -> Result<Option<String>, String> {
    let state = app.state::<SnippingKeyState>();
    let slot = state
        .0
        .lock()
        .map_err(|_| "estado de Impr Pant bloqueado".to_string())?;
    Ok(slot.clone())
}

/// Returns the user-facing warning; the technical detail only goes to the log.
fn fail(wanted: bool, action: &str, detail: &str) -> String {
    eprintln!("[snipping-key] no se pudo {action}: {detail}");
    if wanted { DISABLE_WARNING } else { RESTORE_WARNING }.to_string()
}

fn sync(app: &AppHandle, wanted: bool) -> Result<(), String> {
    if !cfg!(windows) {
        return Ok(());
    }
    let stored = load_stored(app).map_err(|err| fail(wanted, "leer el valor guardado", &err))?;
    if wanted {
        enable(app, stored).map_err(|err| fail(true, "desactivar la tecla Impr Pant", &err))
    } else {
        restore(app, stored).map_err(|err| fail(false, "restaurar la tecla Impr Pant", &err))
    }
}

fn enable(app: &AppHandle, stored: Option<RegValue>) -> Result<(), String> {
    let plan = enable_plan(stored, read_value()?);
    // The original is stored before writing, so a crash after the write still allows a
    // restore. If the write fails, the stored original matches the untouched value.
    if let Some(original) = plan.original_to_store {
        save_stored(app, Some(original))?;
    }
    if plan.write_zero {
        apply_op(RegOp::Set(0))?;
    }
    Ok(())
}

fn restore(app: &AppHandle, stored: Option<RegValue>) -> Result<(), String> {
    let Some(op) = disable_plan(stored) else {
        return Ok(());
    };
    apply_op(op)?;
    save_stored(app, None)
}

fn load_stored(app: &AppHandle) -> Result<Option<RegValue>, String> {
    let store = app.store(STORE_FILE).map_err(|err| err.to_string())?;
    match store.get(STORE_KEY) {
        Some(value) => serde_json::from_value(value.clone())
            .map(Some)
            .map_err(|err| err.to_string()),
        None => Ok(None),
    }
}

fn save_stored(app: &AppHandle, value: Option<RegValue>) -> Result<(), String> {
    let store = app.store(STORE_FILE).map_err(|err| err.to_string())?;
    match value {
        Some(original) => {
            let json = serde_json::to_value(original).map_err(|err| err.to_string())?;
            store.set(STORE_KEY, json);
        }
        None => {
            store.delete(STORE_KEY);
        }
    }
    store.save().map_err(|err| err.to_string())
}

#[cfg(windows)]
fn read_value() -> Result<RegValue, String> {
    use std::io::ErrorKind;

    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let key = match RegKey::predef(HKEY_CURRENT_USER).open_subkey(KEYBOARD_SUBKEY) {
        Ok(key) => key,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(RegValue::Absent),
        Err(err) => return Err(err.to_string()),
    };
    match key.get_value::<u32, _>(VALUE_NAME) {
        Ok(value) => Ok(RegValue::Dword(value)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(RegValue::Absent),
        Err(err) => Err(err.to_string()),
    }
}

#[cfg(windows)]
fn apply_op(op: RegOp) -> Result<(), String> {
    use std::io::ErrorKind;

    use winreg::enums::{HKEY_CURRENT_USER, KEY_WRITE};
    use winreg::RegKey;

    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(KEYBOARD_SUBKEY, KEY_WRITE)
        .map_err(|err| err.to_string())?;
    match op {
        RegOp::Set(value) => key
            .set_value(VALUE_NAME, &value)
            .map_err(|err| err.to_string()),
        RegOp::Delete => match key.delete_value(VALUE_NAME) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err.to_string()),
        },
    }
}

#[cfg(not(windows))]
fn read_value() -> Result<RegValue, String> {
    Ok(RegValue::Absent)
}

#[cfg(not(windows))]
fn apply_op(_op: RegOp) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_to_on_with_absent_original_stores_absent_and_writes_zero() {
        assert_eq!(
            enable_plan(None, RegValue::Absent),
            EnablePlan { original_to_store: Some(RegValue::Absent), write_zero: true }
        );
    }

    #[test]
    fn off_to_on_with_zero_original_stores_zero_without_writing() {
        assert_eq!(
            enable_plan(None, RegValue::Dword(0)),
            EnablePlan { original_to_store: Some(RegValue::Dword(0)), write_zero: false }
        );
    }

    #[test]
    fn off_to_on_with_one_original_stores_one_and_writes_zero() {
        assert_eq!(
            enable_plan(None, RegValue::Dword(1)),
            EnablePlan { original_to_store: Some(RegValue::Dword(1)), write_zero: true }
        );
    }

    #[test]
    fn reenabling_by_windows_keeps_the_stored_original() {
        assert_eq!(
            enable_plan(Some(RegValue::Dword(1)), RegValue::Dword(1)),
            EnablePlan { original_to_store: None, write_zero: true }
        );
    }

    #[test]
    fn already_on_and_zero_writes_nothing() {
        assert_eq!(
            enable_plan(Some(RegValue::Dword(1)), RegValue::Dword(0)),
            EnablePlan { original_to_store: None, write_zero: false }
        );
    }

    #[test]
    fn on_to_off_restores_the_stored_value() {
        assert_eq!(disable_plan(Some(RegValue::Dword(1))), Some(RegOp::Set(1)));
        assert_eq!(disable_plan(Some(RegValue::Dword(0))), Some(RegOp::Set(0)));
    }

    #[test]
    fn restoring_an_absent_original_deletes_the_value() {
        assert_eq!(disable_plan(Some(RegValue::Absent)), Some(RegOp::Delete));
    }

    #[test]
    fn off_without_a_stored_original_never_writes() {
        assert_eq!(disable_plan(None), None);
    }

    #[test]
    fn absent_original_is_stored_as_null() {
        let json = serde_json::to_value(RegValue::Absent).expect("serializa");
        assert!(json.is_null());
        let back: RegValue = serde_json::from_value(json).expect("deserializa");
        assert_eq!(back, RegValue::Absent);
        let dword: RegValue = serde_json::from_value(serde_json::json!(1)).expect("deserializa");
        assert_eq!(dword, RegValue::Dword(1));
    }
}
