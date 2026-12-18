<!-- lastCommit: 79b353f | lastHarness: opencode | updatedAt: 2026-12-18T14:11:52.117Z -->

# Estado - recortes-pro

## Objetivo
App de escritorio Windows (Tauri 2 + Rust + Vite/TS) para capturar pantalla, anotar, fijar,
hacer OCR y grabar MP4 con audio, con barra flotante, bandeja y atajos globales.

## Fase
**v0.2.0 publicada** (release `v0.2.0`, Latest) con **actualizaciones contra GitHub**:
comprobación al arrancar (máx. 1/día), aviso en bandeja + notificación, botón
«Buscar actualizaciones» en Ajustes con mensaje siempre visible, e instalación firmada
con minisign. Antes: arranque en segundo plano (solo bandeja), sin navegadores,
«Acerca de guiño» (yacodev) e Impr Pant automático.

## Máquina de desarrollo (estado real)
- Instalada la versión **NSIS 0.2.0** en `%LOCALAPPDATA%\guiño\guino.exe` (FileVersion 0.2.0,
  CompanyName=yacodev), en ejecución y arrancando en segundo plano (ventana principal oculta,
  `tray_icon_app` presente).
- El **autostart se re-apuntó solo** a la ruta NSIS (`apply_autostart` re-registra el exe en
  ejecución), como se esperaba. El portable queda como copia redundante.
- `release/` estandarizado a nombres ASCII: `guino_0.2.0_x64-setup.exe` (+ `.sig`),
  `Guino-Portable_0.2.0_x64.zip`, `latest.json` y `Guino-Portable\guino.exe`. Retirados los
  artefactos 0.1.9 y la copia con `ñ`.

## Verificado (18/12)
- `cargo clippy --all-targets -- -D warnings` EXIT 0; `cargo test` 123 pass / 0 fail / 4 ign.
- `npx tsc --noEmit` EXIT 0; `npm test` 49/49; `npm run build` OK; `npx tauri build` con firma OK.
- **Flujo de actualización completo contra un servidor local** (build debug +
  `GUINO_UPDATE_ENDPOINT` + `GUINO_UPDATE_AUTOINSTALL`): comprobación → descarga →
  verificación de firma → instalación. La app se cerró sola y quedó instalado el NSIS 0.2.0.
- **La firma se rechaza si la versión anunciada no coincide** con la firmada (probado a
  propósito: manifiesto 0.2.1 con instalador firmado 0.2.0 → error claro).
- Endpoint real `https://github.com/yassercu/recortes-pro/releases/latest/download/latest.json`
  responde 200 con `version 0.2.0` y la URL/firma correctas.

## Artefactos del release v0.2.0
- `guino_0.2.0_x64-setup.exe` 2 766 983 B SHA256 `5178E9F93B153486…`
- `Guino-Portable_0.2.0_x64.zip` 3 475 180 B SHA256 `27C6A9C6CA21EDDC…`
- `latest.json` 789 B (manifiesto del updater)

## SIGUIENTE PASO
1. QA manual en Windows 11 (requiere clic): Ajustes → «Buscar actualizaciones» debe decir
   «Ya tienes la última versión (0.2.0)»; y con una versión posterior publicada, el item de
   bandeja «Actualizar a X.Y.Z» + instalación.
2. Firmar el instalador con certificado de código antes de distribuirlo (SmartScreen).
3. Opcional: retirar `.ai/publish-0.1.9.ps1` y logs de publicación ya usados.

## No tocar sin leer
- `link.exe` no está en PATH: Cargo y Tauri deben ejecutarse dentro de `vcvars64.bat` (ver `ENV.md`).
- Las ventanas nuevas necesitan su label en `src-tauri/capabilities/default.json`.
- `com.isla360.guino` se mantiene para no romper ajustes guardados.
- La clave privada del updater está en `C:\Users\yconf\infra\secrets\` (fuera del repo).
  **Nunca** se sube; sin ella no hay actualizaciones nuevas.
- `GUINO_UPDATE_AUTOINSTALL` solo existe en `debug_assertions`; no activar en release.
