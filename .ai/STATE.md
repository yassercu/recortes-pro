<!-- lastCommit: c742843 | lastHarness: opencode | updatedAt: 2026-12-18T09:26:37.534Z -->

# Estado - recortes-pro

## Objetivo
App de escritorio Windows (Tauri 2 + Rust + Vite/TS) para capturar pantalla, anotar, fijar,
hacer OCR y grabar MP4 con audio, con barra flotante, bandeja y atajos globales.

## Fase
Lotes 1-6 + rebrand `guiño`. **v0.1.9 publicada**: release `v0.1.9` en GitHub (Latest,
2026-12-18T09:26:05Z, tag `v0.1.9` sobre el commit `c742843` en `origin/main`), con assets
descargados y verificados por SHA256.

## Incluido en 0.1.9 (commits 8318be1 y c742843)
- **Arranque en segundo plano**: en `lib.rs` el `setup` ya no llama a `actions::show_toolbar`;
  la app queda solo con el icono de bandeja. La barra aparece con el atajo principal, clic en
  la bandeja o una segunda ejecución (single-instance sigue mostrándola). `tauri.conf.json`:
  `main` con `visible:false` y `focus:false`. El asistente de primer arranque
  (`first_run_done == false`) sigue abriéndose una sola vez y al cerrarse deja la app en la bandeja.
- **Sin integración con navegadores** (sin extensión, `guino://`/`recortes://` ni deep link).
- **«Acerca de guiño»** desde bandeja y Ajustes (versión runtime, creador yacodev, copyright).
- **Impr Pant**: guarda/restaura `PrintScreenKeyForSnippingEnabled` de Windows.
- **Creador yacodev** en binario, instalador y docs (`com.isla360.guino` se mantiene).
- Docs actualizadas (`README.md`, `docs/SPEC.md` puntos 10 y 12).

## Verificado (18/12)
- `npx tsc --noEmit` EXIT 0; `npm test` 49/49; `npm run build` OK;
  `cargo test` EXIT 0; `cargo clippy --all-targets -- -D warnings` EXIT 0; `npx tauri build` OK.
- Smoke del portable: arranca y responde a los 8 s, ventana Tauri `guiño` con
  `IsWindowVisible=False` y ventana `tray_icon_app` presente; una segunda ejecución deja un
  solo proceso y muestra la barra en su posición (726,24)-(1194,84). Proceso de prueba cerrado.
  La instancia antigua (PID 4180) se cerró para reemplazar el exe.
- **Artefactos `release/` y del release**:
  - `guiño_0.1.9_x64-setup.exe` (asset `guino_0.1.9_x64-setup.exe`) 2 069 512 B
    SHA256 `327085E40EF18ED8F7D50FEE118F29140FA87AC3E18A080B17AE2E938AB0CD5F`
  - `Guino-Portable_0.1.9_x64.zip` 2 614 182 B
    SHA256 `CBF658BF46D5BB20D11FEA68CC35CBBA42F02C56FF5A9F8A35B993418E8F830D`
  - `Guino-Portable\guino.exe` 6 130 688 B
    SHA256 `15467BEF68DDE3A46741B9FB07F5D7E5DF1936865B441D449145A37C101B912E`

## SIGUIENTE PASO
1. QA visual en Windows 11: arranque sin ventana, icono en bandeja, «Acerca de guiño» desde
   bandeja y Ajustes, Impr Pant real (no abre Recortes), barra rápida (Desenfocar suave vs
   Censurar fuerte), asistente en primer arranque real (con `firstRunDone=false`).
2. Firmar el instalador (certificado de código) antes de distribuirlo.
3. Opcional: retirar `.ai/publish-0.1.9.ps1` y logs de publicación ya usados.

## No tocar sin leer
- `link.exe` no está en PATH: Cargo y Tauri deben ejecutarse dentro de `vcvars64.bat` (ver `ENV.md`).
- Las ventanas nuevas necesitan su label en `src-tauri/capabilities/default.json`.
- `release/Guino-Portable/guino.exe` es el destino del autostart: no moverlo sin actualizar el Run.
- `com.isla360.guino` se mantiene para no romper ajustes guardados.
