<!-- lastCommit: b334650 | lastHarness: opencode | updatedAt: 2026-12-17T12:00:00.000Z -->

# Estado — recortes-pro

## Objetivo
App de escritorio Windows (Tauri 2 + Rust + Vite/TS) para capturar pantalla, anotar, fijar,
hacer OCR y grabar MP4 con audio, con barra flotante, bandeja y atajos globales.

## Fase
Lotes 1–6 + rebrand `guiño`. **v0.1.9 compilada** (0.1.8 publicada con la barra «Desenfocar» y
edición rápida). 0.1.9: se retira la integración con navegadores (extensión MV3, `guino://`,
`recortes://`, deep-link, asistente de navegadores) y se añade la ventana **Acerca de guiño**.

## Trabajo en curso (SIN COMMIT)
- **Retirada de la extensión**: borrados `extension/`, `scripts/gen-extension-key.mjs`,
  `src-tauri/src/browser.rs` y `deeplink.rs`; quitados `tauri-plugin-deep-link`,
  `percent-encoding`, el `resources` del bundle y el plugin `deep-link` de `tauri.conf.json`.
  El single-instance sigue: una segunda copia solo muestra la barra. El asistente tiene 2 pasos
  (atajo principal y chuleta de atajos; los atajos de la chuleta pasan a los valores por defecto).
- **Acerca de guiño**: ventana `about` (`src/about.html|ts`, `styles/about.css`, `lib/about-info.ts`),
  abierta desde la bandeja y desde el botón al final de Ajustes; versión con `getVersion()`
  (`core:app:default`), sin llamadas de red. Capability `about` añadida.
- **Versión 0.1.9** en `package.json`, `Cargo.toml` y `tauri.conf.json`.
- **Verificado**: `tsc --noEmit` EXIT 0; `npm test` 49/49; `npm run build` EXIT 0; `cargo test`
  117 OK / 0 fallidos / 4 ignorados; `cargo clippy --all-targets -- -D warnings` EXIT 0;
  `npx tauri build` EXIT 0 (NSIS 1,97 MiB).
- **release/** actualizado a 0.1.9: `guiño_0.1.9_x64-setup.exe` (2 069 604 B, SHA256
  6228919FAD0F8510F7C1FDBF155F35C104A80AB68C6E61B52688190804205013) y `Guino-Portable_0.1.9_x64.zip`
  (2 614 197 B, SHA256 85913D5709826B5CA9AC7765A7DF98846164275E3C0A9B384E7C4281D4AC703A; solo
  `Guino-Portable\guino.exe`). Retirados los artefactos 0.1.8 y `Guino-Portable\extension\`.
- **Smoke test** del portable: arranca, sigue vivo y `Responding=True` a los 6 s, se cierra sin
  dejar procesos. El Run de inicio apunta a `release\Guino-Portable\guino.exe` (sin cambios).
- **Creador → yacodev** (ISLA360 solo queda en el identificador `com.isla360.guino`, que se mantiene
  para no romper config/ajustes guardados): editados `Cargo.toml` (authors), `tauri.conf.json`
  (publisher, copyright), `README.md` y `docs/SPEC.md` (`about.html` ya era yacodev). **Rebuild
  0.1.9** con `npx tauri build` (113 s, EXIT 0): instalador `guiño_0.1.9_x64-setup.exe` 2 068 936 B
  SHA256 `C0F93B8F…259BC8`; `Guino-Portable\guino.exe` 6 130 688 B (FileVersion 0.1.9,
  CompanyName=yacodev, LegalCopyright «© 2026 yacodev»); zip `Guino-Portable_0.1.9_x64.zip`
  2 614 155 B SHA256 `B38D064A…67C83EF`. Smoke del portable OK (7 s, Responding, cierre limpio).
  Detalle en `.ai/build-0.1.9.log`.
  **Sin verificar**: ítem «Acerca de guiño» de la bandeja y la ventana en pantalla (solo por
  compilación y revisión de código), CompanyName/Publisher del instalador NSIS (LegalCopyright sí),
  y QA de primer arranque.
- Usuarios con la extensión instalada: su carpeta `%LOCALAPPDATA%\RecortesPro\extension` y la
  política `AutoLaunchProtocolsFromOrigins` quedan huérfanas (no se borran desde la app).

## SIGUIENTE PASO
1. QA visual en Windows 11: abrir «Acerca de guiño» desde la bandeja y desde Ajustes (versión,
   Esc, Cerrar, foco) y el asistente de 2 pasos en primer arranque.
2. Decidir commit y release de 0.1.9 (no se ha hecho commit ni push).
3. Verificar el interruptor «Usar Impr Pant para capturar» desde Ajustes (Windows debe quedar sin
   abrir la captura nativa con él activo).
4. Firmar el instalador (certificado de código) antes de distribuirlo.
5. Opcional: renombrar el repo en GitHub (`recortes-pro` → `guino`) y sacar `release/` del
   historial git si se quiere un repo ligero.

## No tocar sin leer
- `link.exe` no está en PATH: Cargo y Tauri deben ejecutarse dentro de `vcvars64.bat` (ver `ENV.md`).
- Las ventanas nuevas necesitan su label en `src-tauri/capabilities/default.json`.
- `release/Guino-Portable/guino.exe` es el destino del autostart: no moverlo sin actualizar el Run.

## Verify
```bash
cd src-tauri && cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && cargo clippy --all-targets -- -D warnings && cargo test'
npx tsc --noEmit && npm test && npm run build
```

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
