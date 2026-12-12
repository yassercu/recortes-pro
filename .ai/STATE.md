<!-- lastCommit: 72e873e | lastHarness: opencode | updatedAt: 2026-12-12T01:15:08.134Z -->

# Estado — recortes-pro

## Objetivo
App de escritorio Windows (Tauri 2 + Rust + Vite/TS) para capturar pantalla, anotar, fijar,
hacer OCR y grabar MP4 con audio, con barra flotante, bandeja y atajos globales.

## Fase
Lotes 1–6 implementados + rebrand a `guiño`; v0.1.2 publicada en GitHub
(`yassercu/recortes-pro`, release v0.1.2 con instalador NSIS y portable). v0.1.3 en el árbol
(sin empaquetar): atajos globales con mnemónicos en español (S mostrar, C capturar región,
V ventana, T toda la pantalla, G grabar, P parar), atajo dedicado de parar grabación y menú +
tooltip de bandeja que muestran los atajos. Queda QA manual de GUI, firma de código y
publicación en la Web Store.

## Trabajo en curso (SIN COMMIT)
Nada pendiente. El commit de 0.1.3 incluye: campo `hotkeyStopRecording` (serde default),
`Settings::migrate_hotkeys()` en `load()` (solo si los cinco atajos siguen siendo los antiguos
S/R/W/F/V), `Action::StopRecording` → `record::stop_only` (hilo propio, no-op si no graba),
registro del sexto atajo, etiquetas del menú de bandeja con el atajo, `tray::refresh` desde
`save_settings`, tooltip multilínea (`tooltip_for`, 116 caracteres con los valores por defecto,
límite Windows 127), fila nueva en Ajustes, combos sugeridos de la extensión (C/V/T/G) y docs.

## SIGUIENTE PASO
1. Empaquetar 0.1.3 (`npx tauri build`) y publicar el release con el instalador NSIS y el portable.
2. QA manual en Windows 11: primer arranque (wizard), detección real de navegadores,
   `install_extension` (copia a `%LOCALAPPDATA%\RecortesPro\extension` + portapapeles) y
   `set_protocol_policy` en Chrome/Edge/Brave (debe desaparecer el aviso de `guino://`).
3. Verificar en caliente el tooltip de la bandeja (cabe en 127 caracteres) y que Parar grabación
   no arranca una grabación cuando no hay ninguna.
4. Firmar el instalador (certificado de código) antes de distribuirlo.
5. Publicar la extensión en Chrome Web Store o documentar la carga descomprimida definitiva.
6. Opcional: renombrar el repo en GitHub (`recortes-pro` → `guino`) y sacar `release/` del
   historial git si se quiere un repo ligero.

## No tocar sin leer
- `link.exe` no está en PATH: Cargo y Tauri deben ejecutarse dentro de `vcvars64.bat` (ver `ENV.md`).
- El ID de la extensión es fijo (`ahnlnofohkmhbiifnhebkipdknmpoban`); cambiarlo rompe la política
  `AutoLaunchProtocolsFromOrigins` y el README de `extension/`.
- Vivaldi y Opera no soportan políticas: `browser.rs` los marca `policy_supported=false`.
- Las ventanas nuevas necesitan su label en `src-tauri/capabilities/default.json`.

## Verify
```bash
cd src-tauri && cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && cargo clippy --all-targets -- -D warnings && cargo test'
npx tsc --noEmit && npm test && npm run build
```
