<!-- lastCommit: 05f17ec | lastHarness: opencode | updatedAt: 2026-12-11T18:34:30.123Z -->

# Estado — recortes-pro

## Objetivo
App de escritorio Windows (Tauri 2 + Rust + Vite/TS) para capturar pantalla, anotar, fijar,
hacer OCR y grabar MP4 con audio, con barra flotante, bandeja y atajos globales.

## Fase
Lotes 1–5 implementados (base, capturas, editor/OCR, grabación, asistente+varios). Empaquetado
NSIS configurado. Queda QA manual de GUI, firma de código y publicación en la Web Store.

## Trabajo en curso (SIN COMMIT)
Nada pendiente. Batch 5 implementado y verificado: clippy `-D warnings`, 77 tests Rust, tsc,
18 tests Vitest y build de Vite en verde. Instalador NSIS generado:
`src-tauri/target/release/bundle/nsis/Recortes Pro_0.1.0_x64-setup.exe` (1,97 MB);
`recortes-pro.exe` 5,75 MB. Recursos verificados en `target/release/extension/` con `icons/`
intacto.

## SIGUIENTE PASO
1. QA manual en Windows 11: primer arranque (wizard), detección real de navegadores,
   `install_extension` (copia a `%LOCALAPPDATA%\RecortesPro\extension` + portapapeles) y
   `set_protocol_policy` en Chrome/Edge/Brave (debe desaparecer el aviso de `recortes://`).
2. Firmar el instalador (certificado de código) antes de distribuirlo.
3. Publicar la extensión en Chrome Web Store o documentar la carga descomprimida definitiva.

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
