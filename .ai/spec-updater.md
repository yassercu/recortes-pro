# Spec — actualizaciones contra GitHub (v0.2.0)

Objetivo: la app comprueba al arrancar si GitHub tiene una versión más nueva, avisa sin bloquear,
y el botón «Buscar actualizaciones» de Ajustes siempre responde con un mensaje claro (nunca deja
al usuario esperando). Instalación con el updater oficial de Tauri (NSIS).

## Decisiones ya tomadas (no re-litigar)
- Updater oficial `tauri-plugin-updater` (firma minisign obligatoria).
- Endpoint: `https://github.com/yassercu/recortes-pro/releases/latest/download/latest.json`.
- Al arrancar: comprobación silenciosa, máx. 1 vez cada 24 h. Si hay versión nueva: notificación
  del sistema + item de bandeja «Actualizar a X.Y.Z». **No** se instala sin clic del usuario.
- El instalador NSIS se instala en `%LOCALAPPDATA%`; el autostart ya se re-apunta solo al relanzar
  (`apply_autostart` re-registra). No tocar el autostart.
- Clave privada fuera del repo (la gestiona el orquestador, **no** la toques ni la leas).

## Hechos de API verificados (Context7, no inventar)
- `tauri_plugin_updater::UpdaterExt` da `app.updater_builder()`.
- `UpdaterBuilder::timeout(Duration)` fija timeout de check **y** descarga. Sin timeout, la
  petición no caduca (por eso hay que fijarlo).
- `updater.check().await -> Result<Option<Update>, Error>`; `Update` tiene `version`
  (`semver::Version`), `current_version: String`, `body: Option<String>`.
- `update.download_and_install(on_chunk, on_download_finish).await` — en Windows la app se cierra
  sola al instalar.
- Plugin: `.plugin(tauri_plugin_updater::Builder::new().build())`.
- Config en `tauri.conf.json`: `plugins.updater.{pubkey,endpoints}` y
  `bundle.createUpdaterArtifacts: true`.
- En Windows el artefacto firmable es el propio instalador NSIS (`…-setup.exe` + `.sig`);
  `latest.json` lleva `platforms["windows-x86_64"].{url,signature}` (contenido del `.sig`, no ruta).

## Archivos

### 1. `src-tauri/Cargo.toml`
Añadir `tauri-plugin-updater = "2"` (junto a los demás plugins, orden alfabético).

### 2. `src-tauri/src/updater.rs` (nuevo)
Módulo único de actualizaciones. Comentarios en inglés, UI en español.

- `const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);`
- `const STORE_FILE: &str = "updater.json";` y `const LAST_CHECK_KEY: &str = "lastCheck";`
  (store aparte de `settings.json` para no tocar el struct `Settings`).
- Enum serializable del resultado, **siempre** con mensaje para la UI:
  ```rust
  #[derive(Debug, Clone, PartialEq, Serialize)]
  #[serde(rename_all = "camelCase", tag = "state", content = "data")]
  pub enum UpdateCheck {
      UpToDate { currentVersion: String },
      Available { currentVersion: String, version: String, notes: Option<String> },
      Failed { currentVersion: String, message: String },
  }
  ```
- `pub struct PendingUpdate(pub Mutex<Option<Update>>);` con `Default`.
- `fn endpoint_override() -> Option<Url>`: lee `GUINO_UPDATE_ENDPOINT` (solo para pruebas
  locales; si no está, `None`). Documentar en el doc-comment que es de desarrollo.
- `fn build_updater(app: &AppHandle) -> Result<tauri_plugin_updater::Updater, String>`:
  `updater_builder()`, `.timeout(REQUEST_TIMEOUT)`, y `.endpoints(vec![url])` solo si hay override.
- `fn current_version(app: &AppHandle) -> String` con `app.package_info().version.to_string()`.
- `fn last_check(store) -> Option<String>` / `fn save_last_check(store, now) -> Result<(), String>`
  con `tauri_plugin_store::StoreExt` sobre `STORE_FILE`. Errores mapeados a `String`, sin `unwrap`.
- `#[must_use] pub fn check_due(last: Option<&str>, now: &chrono::DateTime<chrono::Utc>) -> bool`:
  función **pura** y testeable: `true` si nunca se comprobó o si pasaron ≥ 24 h.
- `#[tauri::command] pub async fn check_update(app: AppHandle, pending: State<'_, PendingUpdate>) -> UpdateCheck`
  — devuelve `UpdateCheck` (no `Result`): los fallos de red se reportan como
  `UpdateCheck::Failed { message }` para que la UI siempre muestre algo. Si hay `Some(update)`,
  guarda el `Update` en `pending` y devuelve `Available`.
- `#[tauri::command] pub async fn install_update(app: AppHandle, pending: State<'_, PendingUpdate>, on_event: tauri::ipc::Channel<DownloadEvent>) -> Result<(), String>`
  — `take()` del pendiente; si no hay, error `"no hay ninguna actualización pendiente"`.
  Emite progreso por el canal.
- `#[derive(Clone, Serialize)] #[serde(tag = "event", content = "data")] pub enum DownloadEvent`
  con `Started { contentLength: Option<u64> }`, `Progress { chunkLength: usize }`, `Finished`.
- `pub fn notify_available(app: &AppHandle, version: &str)` — notificación del sistema
  (seguir el patrón de uso de `tauri_plugin_notification` que ya existe en `ocr.rs`).
- Tests unitarios (`#[cfg(test)]`) de `check_due` (nunca, hoy, hace 23 h, hace 25 h) y de la
  serialización de `UpdateCheck` (claves camelCase y `state`/`data`).

### 3. `src-tauri/src/lib.rs`
- `mod updater;`
- `.plugin(tauri_plugin_updater::Builder::new().build())` en el builder.
- `.manage(updater::PendingUpdate::default())`.
- Comandos `updater::check_update`, `updater::install_update` en `generate_handler!`.
- En `setup`, tras `tray::create`: lanzar la comprobación en segundo plano
  (`tauri::async_runtime::spawn`) que:
  1. carga el store y decide con `check_due`;
  2. si toca, ejecuta el check, guarda `lastCheck` y, si hay versión nueva, llama a
     `tray::refresh_update(&handle, Some(version))` + `updater::notify_available`.
  Todo con `eprintln!` en los errores; **nunca** bloquear el `setup` ni mostrar ventana.

### 4. `src-tauri/src/tray.rs`
- Añadir el item `update` al menú (id `"check-update"`, texto inicial «Buscar actualizaciones…»),
  colocado justo antes del separador de «Ajustes…».
- `action_for` NO lo mapea (no es una `Action`): tratarlo en `on_menu_event` antes.
- Comportamiento al hacer clic: si hay `PendingUpdate` → `install_update` (lanzar async, los
  errores van a `eprintln!`); si no → `check_update` y, según el resultado, notificación
  («Ya tienes la última versión» / «Nueva versión X disponible» / error) + `refresh_update`.
- `pub fn refresh_update(app: &AppHandle, version: Option<&str>)`: con `Some(v)` pone el texto
  «Actualizar a {v}»; con `None` vuelve a «Buscar actualizaciones…». Guardar el `MenuItem` en
  `Items` (o en un estado aparte) para poder retextearlo.

### 5. `src-tauri/tauri.conf.json`
- `bundle.createUpdaterArtifacts: true`.
- `plugins.updater.pubkey` (clave pública minisign ya generada, usar tal cual):
  `dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEI5RkYxRENCMkUyQ0ZDQkQKUldTOS9Dd3V5eDMvdVphdTFvelpKZ0dOSE1GazlxcjNldmRBaVFiSkErREhPM1lMQUptMnJKQmQK`
- `plugins.updater.endpoints: ["https://github.com/yassercu/recortes-pro/releases/latest/download/latest.json"]`.

### 5b. Versión 0.2.0
Subir la versión a `0.2.0` en `package.json`, `src-tauri/Cargo.toml` y
`src-tauri/tauri.conf.json` (feature nueva). No tocar `identifier`.

### 6. Frontend
- `src/lib/api.ts`: tipos `UpdateCheck` (unión discriminada por `state`, campos camelCase) y
  wrappers `checkUpdate(): Promise<UpdateCheck>` e `installUpdate(onEvent)` usando
  `Channel` de `@tauri-apps/api/core`. Sin `any`.
- `src/settings.html`: nueva sección `card` «Actualizaciones» (después de «Sistema», antes del
  enlace a Acerca de) con: versión actual, botón `#btn-check-update` «Buscar actualizaciones»,
  línea de estado `#updateStatus` (`role="status"`) y botón `#btn-install-update` oculto.
- `src/settings.ts`: cablear. El botón de comprobar se deshabilita mientras dura la petición y
  siempre termina escribiendo un mensaje en `#updateStatus`:
  - `upToDate` → «Ya tienes la última versión (X).» tone `ok`
  - `available` → «Nueva versión X disponible.» tone `ok` + mostrar botón «Instalar X»
  - `failed` → «No se pudo comprobar: {message}» tone `error`
  La instalación muestra el progreso (porcentaje si hay `contentLength`) y avisa de que la app se
  cerrará para instalar.
- Reutilizar las clases CSS existentes (`card`, `row`, `btn`, `inline-status`/`inline-warning`).

## Restricciones
- Diff mínimo; no reformatear código ajeno. Sin `any`, sin `unwrap()` en código no test.
- No cambiar `identifier`, ni el struct `Settings`, ni los atajos.
- No tocar `release/` ni publicar nada.
- Verificar al final: `cargo clippy --all-targets -- -D warnings`, `cargo test`,
  `npx tsc --noEmit`, `npm test`, `npm run build` (dentro de `vcvars64.bat` para cargo; ver `.ai/ENV.md`).
