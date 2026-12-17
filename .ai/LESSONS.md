# Lecciones — trampas ya pisadas

Append-only. Formato: **Síntoma** → **Causa raíz** → **Fix**.

## Build / Tauri

1. **Síntoma:** `error: linker 'link.exe' not found` al compilar.
   **Causa:** MSVC Build Tools no está en el PATH de PowerShell.
   **Fix:** ejecutar Cargo/Tauri con `cmd /c '"...\vcvars64.bat" && <comando>'` desde `src-tauri`.

1b. **Síntoma:** `Espacio en disco insuficiente (os error 112)` y `rustc-LLVM ERROR: IO failure`.
   **Causa:** `target/debug` crece a ~20 GB y el `release` con LTO necesita otros ~10 GB.
   **Fix:** borrar `src-tauri/target/debug` (regenerable) antes de `npx tauri build`; no borrar
   `target/release` a medias o se recompila todo.

2. **Síntoma:** ventana nueva abre en blanco / `not allowed` en la consola del webview.
   **Causa:** el label no está en `src-tauri/capabilities/default.json`.
   **Fix:** añadir el label (o patrón) a `windows` del capability antes de crearla.

2b. **Síntoma:** la extensión instalada desde el bundle no carga (iconos rotos, manifest inválido).
   **Causa:** `bundle.resources` con glob (`../extension/**/*`) aplana las subcarpetas en el destino.
   **Fix:** usar el mapeo de directorio con barra final: `{ "../extension/": "extension/" }`.
   Verificar que `target/release/extension/icons/` mantiene la jerarquía tras `tauri build`.
    *(Ya no aplica desde 0.1.9: se retiró la extensión y su `bundle.resources`.)*

3. **Síntoma:** el paso pedido al abrir el asistente se pierde.
   **Causa:** emitir un evento antes de que el webview escuche.
   **Fix:** guardar el paso en `actions::WelcomeState` y consumirlo con `welcome_take_step`
   desde el frontend; el evento `welcome-step` solo para ventanas ya cargadas.

## Navegadores *(retirado en 0.1.9)*

4. **Síntoma:** la extensión cambia de ID tras reinstalar.
   **Causa:** se editó o eliminó la `key` del `manifest.json`.
   **Fix:** mantener la clave pública; el ID `ahnlnofohkmhbiifnhebkipdknmpoban` está fijado en
   `browser.rs::EXTENSION_ID` y en el README de la extensión.
    *(Ya no aplica desde 0.1.9: `browser.rs` y `extension/` se eliminaron.)*

## Shell / tooling

5. **Síntoma:** `cmd /c "call "C:\Program Files (x86)\...\vcvars64.bat" && cargo test"` desde PowerShell
   falla con `'x86' no se reconoce como nombre de un cmdlet`.
   **Causa:** PowerShell reparte mal las comillas anidadas al pasarlas a `cmd /c`.
   **Fix:** escribir un `.cmd` temporal (`call vcvars64.bat`, `cd`, comando) y ejecutarlo con `cmd /c ruta\build.cmd`.
