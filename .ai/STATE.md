<!-- lastCommit: ddbbbcf | lastHarness: opencode | updatedAt: 2026-12-11T19:51:02.233Z -->

# Estado — recortes-pro

## Objetivo
App de escritorio Windows (Tauri 2 + Rust + Vite/TS) para capturar pantalla, anotar, fijar,
hacer OCR y grabar MP4 con audio, con barra flotante, bandeja y atajos globales.

## Fase
Lotes 1–6 implementados + rebrand a `guiño` (v0.1.1) publicado en GitHub
(`yassercu/recortes-pro`, release v0.1.1 con instalador NSIS y portable). Queda QA manual de
GUI, firma de código y publicación en la Web Store.

## Trabajo en curso (SIN COMMIT)
Nada. Rebrand commiteado (`4021deb`), previews de ajustes/asistente regeneradas con la marca
nueva y artefactos 0.1.1 en `release/` (`ddbbbcf`). Verificado: clippy `-D warnings`, 114 tests
Rust, tsc, 28 tests Vitest, build de Vite y `tauri build` en verde; runtime: proceso `guino`,
título `guiño`, `HKCU\Software\Classes\guino` y `...\recortes` registrados.

## SIGUIENTE PASO
1. QA manual en Windows 11: primer arranque (wizard), detección real de navegadores,
   `install_extension` (copia a `%LOCALAPPDATA%\RecortesPro\extension` + portapapeles) y
   `set_protocol_policy` en Chrome/Edge/Brave (debe desaparecer el aviso de `guino://`).
2. Firmar el instalador (certificado de código) antes de distribuirlo.
3. Publicar la extensión en Chrome Web Store o documentar la carga descomprimida definitiva.
4. Opcional: renombrar el repo en GitHub (`recortes-pro` → `guino`) y sacar `release/` del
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
