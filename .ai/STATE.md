<!-- lastCommit: 05f17ec | lastHarness: opencode | updatedAt: 2026-12-11T18:34:30.123Z -->

# Estado — recortes-pro

## Objetivo
App de escritorio Windows (Tauri 2 + Rust + Vite/TS) para capturar pantalla, anotar, fijar,
hacer OCR y grabar MP4 con audio, con barra flotante, bandeja y atajos globales.

## Fase
Lotes 1–5 implementados (base, capturas, editor/OCR, grabación, asistente+varios) + rebrand a
`guiño` (v0.1.1). Empaquetado NSIS configurado. Queda QA manual de GUI, firma de código y
publicación en la Web Store.

## Trabajo en curso (SIN COMMIT)
Rebrand completo de la marca visible a `guiño` sin tocar identificadores internos (`recortes-pro`,
`recortes_pro`, comandos Tauri, claves de registro de políticas, `%LOCALAPPDATA%\RecortesPro`).
Producto `guiño`, binario ASCII `guino.exe`, protocolo primario `guino://` con alias
`recortes://` registrado, defaults `Pictures\guiño` y
`Captura_{yyyy}-{MM}-{dd}_{HH}{mm}{ss}`. Verificado: clippy `-D warnings`, 114 tests Rust, tsc,
28 tests Vitest y build de Vite en verde. Instalador NSIS generado:
`src-tauri/target/release/bundle/nsis/guiño_0.1.1_x64-setup.exe` (1,99 MB); `guino.exe` 5,80 MB.
Runtime comprobado: ventana `guiño` y `HKCU\Software\Classes\guino` creadas al arrancar.

## SIGUIENTE PASO
1. QA manual en Windows 11: primer arranque (wizard), detección real de navegadores,
   `install_extension` (copia a `%LOCALAPPDATA%\RecortesPro\extension` + portapapeles) y
   `set_protocol_policy` en Chrome/Edge/Brave (debe desaparecer el aviso de `guino://`).
2. Regenerar `docs/preview/*.png` con la marca nueva (los genera el orquestador) y, si se
   distribuye el portable, reconstruir `release/` (aún contiene artefactos 0.1.0).
3. Firmar el instalador (certificado de código) antes de distribuirlo.
4. Publicar la extensión en Chrome Web Store o documentar la carga descomprimida definitiva.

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
