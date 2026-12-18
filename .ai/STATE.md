<!-- lastCommit: c053866 | lastHarness: opencode | updatedAt: 2026-12-18T14:30:30.308Z -->

# Estado - recortes-pro

## Objetivo
App de escritorio Windows (Tauri 2 + Rust + Vite/TS) para capturar pantalla, anotar, fijar,
hacer OCR y grabar MP4 con audio, con barra flotante, bandeja y atajos globales.

## Fase
**v0.2.1 publicada** (release `v0.2.1`, Latest). Actualizaciones contra GitHub con firma
minisign: comprobación al arrancar (máx. 1/día), aviso en bandeja + notificación, tarjeta
«Actualizaciones» en Ajustes que **comprueba al abrirse** y botón «Buscar actualizaciones» con
mensaje siempre visible. Antes: arranque solo en bandeja (0.1.9), sin navegadores, «Acerca de
guiño» (yacodev), Impr Pant automático.

## Corregido en 0.2.1 (bug reportado: botón sin acción aparente)
- **Causa raíz**: `updater::UpdateCheck` serializa con `#[serde(tag="state", content="data")]`
  → `{ state, data: { currentVersion, version, message } }`, pero `src/lib/api.ts` tipaba y
  leía `result.currentVersion` (sin `data`). El mensaje salía como
  «Ya tienes la última versión (undefined).» y el botón como «Instalar undefined».
  **Fix**: tipo `UpdateCheck` con `data` y usos `result.data.*` en `src/settings.ts`.
- **Ajustes comprueba al abrirse** (`void runUpdateCheck()` en `initUpdates`), así el resultado
  aparece sin pulsar nada.
- **Item de bandeja «Buscar actualizaciones…»** sin actualización pendiente ahora abre Ajustes
  (`actions::open_settings` pasó a `pub`) en vez de depender solo de una notificación; con
  actualización pendiente instala directo.
- Nota de diagnóstico: el arreglo se verificó con UI Automation
  (`System.Windows.Automation`) sobre la ventana real.

## Verificado (18/12, v0.2.1)
- `cargo clippy --all-targets -- -D warnings` 0; `cargo test` 123 pass / 0 fail / 4 ign.;
  `npx tsc --noEmit` 0; `npm test` 49/49; `npx tauri build` firmado OK.
- **Actualización real 0.2.0 → 0.2.1 desde GitHub** (0.2.0 instalado, release v0.2.1 publicado,
  «Instalar» pulsado por UIA): descarga, verificación de firma, instalación y app 0.2.1 corriendo.
- **Mensaje corregido en la ventana real** (Ajustes de 0.2.1): «Versión instalada 0.2.1» y
  «Ya tienes la última versión (0.2.1).» tras abrir Ajustes sin pulsar el botón.
- Autostart apunta a `%LOCALAPPDATA%\guiño\guino.exe` (NSIS).

## Artefactos del release v0.2.1 (`release/`)
- `guino_0.2.1_x64-setup.exe` 2 768 176 B (+ `.sig`)
- `Guino-Portable_0.2.1_x64.zip` 3 475 257 B
- `latest.json` 789 B (manifiesto del updater; URL al asset `guino_0.2.1_x64-setup.exe`)

## SIGUIENTE PASO
1. QA manual del resto: «Acerca de guiño» desde bandeja/Ajustes, Impr Pant real, barra rápida
   (Desenfocar suave vs Censurar fuerte), asistente con `firstRunDone=false`, notificaciones
   (toast) de «Actualización disponible» si el sistema las muestra.
2. Firmar el instalador con certificado de código antes de distribuirlo (SmartScreen).
3. Opcional: retirar `.ai/spec-updater.md`, `.ai/release-0.1.9*.md/.ps1`, `.ai/publish-0.1.9.ps1`.

## No tocar sin leer
- `link.exe` no está en PATH: Cargo y Tauri deben ejecutarse dentro de `vcvars64.bat` (ver `ENV.md`).
- Las ventanas nuevas necesitan su label en `src-tauri/capabilities/default.json`.
- `com.isla360.guino` se mantiene para no romper ajustes guardados.
- Clave privada del updater en `C:\Users\yconf\infra\secrets\` (fuera del repo). El `.sig` lleva
  la versión dentro: `latest.json` debe anunciar la misma versión firmada.
- `GUINO_UPDATE_AUTOINSTALL` solo existe en `debug_assertions`.
