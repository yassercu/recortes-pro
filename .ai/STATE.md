<!-- lastCommit: b334650 | lastHarness: opencode | updatedAt: 2026-12-13T17:54:47.316Z -->

# Estado — recortes-pro

## Objetivo
App de escritorio Windows (Tauri 2 + Rust + Vite/TS) para capturar pantalla, anotar, fijar,
hacer OCR y grabar MP4 con audio, con barra flotante, bandeja y atajos globales.

## Fase
Lotes 1–6 + rebrand `guiño`; **v0.1.8 publicada** (0.1.1 rebrand, 0.1.2 fixes, 0.1.3 atajos,
0.1.4 edición rápida en la captura, 0.1.5 ventanas/blur opciones/Impr Pant, 0.1.6 difuminado
adaptativo, 0.1.7 «Desenfocar» reforzado, 0.1.8 «Desenfocar» suave en la barra rápida): edición
rápida en la barra de la selección
(censurar con efecto elegible, señalar, marcar, desenfocar suave, recortar, emoji/imagen,
deshacer) antes de
guardar, formas `redact`/`sticker` reutilizadas por el editor, guardado sin autoescritura
(Editar/Fijar/OCR no guardan; el editor ofrece copia o reemplazo), y sustitución opcional de
Impr Pant. Queda QA manual de GUI, firma de código y publicación en la Web Store.

## Trabajo en curso (SIN COMMIT)
**v0.1.8 publicada** como latest en GitHub (`yassercu/recortes-pro`), con artefactos
`guino_0.1.8_x64-setup.exe` y `Guino-Portable_0.1.8_x64.zip` (SHA256 verificados tras la subida). Cambio de la versión: **botón «Desenfocar» en la barra rápida**
= desenfoque suave de 12 px (misma herramienta `blur` del editor, `drawBlur`); la censura fuerte
sigue siendo Censurar → Desenfocar. Tocado: `QuickTool`/`QUICK_TOOLS` (+test), `src/overlay.html`
(botón entre Marcar y Emoji), `.mini` con `flex-wrap` para pantallas estrechas, README y
`docs/SPEC.md`; `src/overlay.ts` no necesitó cambios (listener `[data-quick]`, `drawShapes`,
`flattenSelection` y undo son genéricos).
Verificado: tsc, 46 tests Vitest, `npm run build`, `tauri build` (2m42s, NSIS 2,01 MiB) y smoke del
binario (`guino.exe` 0.1.8 arranca, responde, se cierra limpio). Paridad medida sobre el bundle:
0 píxeles distintos editor↔overlay, tanto blur suave (radio 12) como censura adaptativa.
`release/` actualizado a 0.1.8: `guiño_0.1.8_x64-setup.exe` (SHA256 ABEBDB41…E85BA) y
`Guino-Portable_0.1.8_x64.zip` (SHA256 E4B11390…97E7); artefactos 0.1.7 retirados.
Ojo: guiño es single-instance; para el smoke hay que cerrar la instancia previa o el proceso nuevo
sale con código 0 al instante (parece «DIED»). Falta QA visual en Windows 11 del reparto de la
barra con el botón nuevo y del resto de flujos (censura, Editar/Fijar/OCR sin archivo, Impr Pant).

En 0.1.7 el efecto de
censura difuminada se llama **Desenfocar** y usa radio adaptativo
(`redactBlurRadius` = min(240, max(24, lado_menor·0.9))) más pirámide reducción/desenfoque/
ampliación por mosaico (`redactDownscale`, tile 3×3, copias opacas para no filtrar alfa), de modo
que el texto queda ilegible y las caras no se reconocen también en zonas pequeñas; el menú queda
con tres opciones (bloque sólido, Desenfocar, pixelado). Verificado: tsc, 41 tests Vitest,
clippy `-D warnings`, 129 tests Rust, `tauri build` OK, e instantánea de runtime (Playwright sobre
la página del editor) con capturas en `%TEMP%\opencode\recortes-blur\{small,large}.png`.
En este cierre: build 0.1.7 (installer NSIS + portable), smoke del binario (arranca, vive 6 s,
responde, se cierra limpio), `release/` actualizado y release v0.1.7 en GitHub (latest).
Ojo al disco: liberar `target/debug` antes de builds grandes.

### Historial relevante
- v0.1.5 arregló las **ventanas en blanco**: `open_editor`, `open_pin`, `open_settings` y
  `open_welcome` construían la ventana en el hilo del comando y bloqueaban el webview; ahora
  `build()` corre en un hilo propio (patrón de `capture::request`).
- Censura con opciones: `RedactShape.mode` ∈ {solid, blur, pixelate} con `#censor-popover` en
  overlay y editor; la opción de sombra (translucent) se eliminó en 0.1.6.
- **Barra del editor** con `flex-wrap` para que Copiar/Guardar/Reemplazar/Fijar/OCR nunca se corten.
- **Impr Pant** opcional (`replace_print_screen`, por defecto off) registra `PrintScreen` →
  CapturaRegión; si otra app lo tiene tomado el fallo se aísla y se registra por stderr.

## SIGUIENTE PASO
1. QA manual en Windows 11: probar en el overlay censurar (bloque sólido / Desenfocar / pixelado)
   sobre texto pequeño y sobre una cara, señalar, marcar, emoji, y que Editar/Fijar/OCR no crean
   archivo; en el editor, «Guardar copia» vs «Reemplazar original».
2. Verificar el interruptor «Usar Impr Pant para capturar» desde Ajustes (y que Windows no abra
   la Captura de pantalla con él activo).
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
