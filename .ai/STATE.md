<!-- lastCommit: b467c2d | lastHarness: opencode | updatedAt: 2026-12-12T01:33:03.520Z -->

# Estado — recortes-pro

## Objetivo
App de escritorio Windows (Tauri 2 + Rust + Vite/TS) para capturar pantalla, anotar, fijar,
hacer OCR y grabar MP4 con audio, con barra flotante, bandeja y atajos globales.

## Fase
Lotes 1–6 implementados + rebrand a `guiño`; v0.1.4 en preparación (rebrand 0.1.1, fixes 0.1.2,
atajos 0.1.3): edición rápida en la barra de la selección (censurar, señalar, marcar, recortar,
emoji/imagen, deshacer) antes de guardar, formas nuevas `redact`/`sticker` reutilizadas por el
editor, y guardado sin autoescritura (Editar/Fijar/OCR no guardan; el editor ofrece copia o
reemplazo). Queda QA manual de GUI, firma de código y publicación en la Web Store.

## Trabajo en curso (SIN COMMIT)
Nada pendiente de código. v0.1.4 incluye: `CaptureIntent::Handoff` (ni guarda ni copia; alimenta
Editar/Fijar/OCR), comando `finish_region_edited` (PNG aplanado en el webview, metadatos por
cabeceras IPC), barra `#quick-tools` en el overlay, aplanado a resolución física con
`drawShape`, `OutputState::capture_path` + `get_capture_path`, `SaveMode::Replace`, y en el
editor botones «Censurar», stickers y «Guardar copia / Reemplazar original». Verificado en
HEAD: tsc, 37 tests Vitest, clippy `-D warnings`, 126 tests Rust; falta el `tauri build` y la
release. Ojo al disco: liberar `target/debug` antes de builds grandes.

## SIGUIENTE PASO
1. Empaquetar 0.1.4, actualizar `release/` y publicar la release v0.1.4 en GitHub.
2. QA manual en Windows 11: probar censurar/señalar/marcar/emoji en el overlay, que Editar/Fijar/OCR
   no crean archivo, y «Guardar copia» vs «Reemplazar original» en el editor.
3. QA del asistente/navegadores y de la bandeja (tooltip y Parar grabación sin grabación).
4. Firmar el instalador (certificado de código) antes de distribuirlo.
5. Opcional: renombrar el repo en GitHub (`recortes-pro` → `guino`) y sacar `release/` del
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
