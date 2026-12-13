<!-- lastCommit: 735cb20 | lastHarness: opencode | updatedAt: 2026-12-13T16:38:52.501Z -->

# Estado — recortes-pro

## Objetivo
App de escritorio Windows (Tauri 2 + Rust + Vite/TS) para capturar pantalla, anotar, fijar,
hacer OCR y grabar MP4 con audio, con barra flotante, bandeja y atajos globales.

## Fase
Lotes 1–6 + rebrand `guiño`; v0.1.6 publicada (0.1.1 rebrand, 0.1.2 fixes,
0.1.3 atajos, 0.1.4 edición rápida en la captura, 0.1.5 ventanas/blur opciones/Impr Pant): edición rápida en la barra de la selección
(censurar con efecto elegible, señalar, marcar, recortar, emoji/imagen, deshacer) antes de
guardar, formas `redact`/`sticker` reutilizadas por el editor, guardado sin autoescritura
(Editar/Fijar/OCR no guardan; el editor ofrece copia o reemplazo), y sustitución opcional de
Impr Pant. Queda QA manual de GUI, firma de código y publicación en la Web Store.

## Trabajo en curso (SIN COMMIT)
Nada pendiente de código. v0.1.5 arregla: (1) **ventanas en blanco** — `open_editor`,
`open_pin`, `open_settings` y `open_welcome` construían la ventana en el hilo del comando y
bloqueaban el webview; ahora `build()` corre en un hilo propio (patrón de `capture::request`).
(2) **Censura con opciones**: `RedactShape.mode` ∈ {solid, blur, pixelate} con
`#censor-popover` en overlay y editor. En v0.1.6 el difuminado es adaptativo y mucho más fuerte
(`redactBlurRadius` = min(240, max(24, lado_menor·0.9)), pirámide reducción/ampliación) y se
quitó la opción de sombra (translucent). (3) **Barra del editor** con `flex-wrap` para que las
acciones (Copiar/Guardar/Reemplazar/Fijar/OCR) nunca se corten. (4) **Impr Pant** opcional
(`replace_print_screen`, por defecto off) registra `PrintScreen` → CapturaRegión.
Verificado: tsc, 40 tests Vitest, clippy `-D warnings`, 129 tests Rust, `tauri build` OK, y en
runtime (CDP): Ajustes abre, editor desde miniatura carga la imagen con «Guardar copia /
Reemplazar original», menú de censura con 4 opciones, e Impr Pant abre la selección al activarlo.
Ojo al disco: liberar `target/debug` antes de builds grandes.

## SIGUIENTE PASO
1. Empaquetar/publicar la release v0.1.5 (hecho en este cierre: instalador + portable).
2. QA manual en Windows 11: probar en el overlay censurar (los 4 efectos), señalar, marcar,
   emoji, y que Editar/Fijar/OCR no crean archivo; en el editor, «Guardar copia» vs «Reemplazar original».
3. Verificar el interruptor «Usar Impr Pant para capturar» desde Ajustes (y que Windows no abra
   la Captura de pantalla con él activo). Nota: el registro de `PrintScreen` puede fallar si otra
   app lo tiene tomado; el fallo se aísla y se registra por stderr.
4. QA del asistente/navegadores y de la bandeja (tooltip y Parar grabación sin grabación).
5. Firmar el instalador (certificado de código) antes de distribuirlo.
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
