## guiño 0.1.9

### Cambios
- **Arranque en segundo plano**: al abrir la app solo aparece el icono en la bandeja del sistema, sin ventana. La barra flotante se muestra con el atajo principal (`Ctrl+Alt+S`), con un clic en el icono de la bandeja o al abrir la app de nuevo. El asistente de primer arranque sigue apareciendo una sola vez (y al cerrarlo deja la app en la bandeja).
- **Retirada la integración con navegadores**: desaparecen la extensión, el esquema `guino://`/`recortes://` y el deep link.
- **Nueva ventana «Acerca de guiño»** desde la bandeja y desde Ajustes: logo, versión leída en tiempo de ejecución, descripción, creador, identificador y copyright. Sin telemetría ni llamadas de red.
- **Creador: yacodev** (antes ISLA360) en el binario, el instalador y la documentación.
- **«Usar Impr Pant para capturar»** ahora desactiva automáticamente la tecla de captura de Windows cuando se activa y la restaura al desactivarla.
- **Barra de edición rápida**: botón «Desenfocar» (suave, mismo efecto que el editor).

### Artefactos
- `guino_0.1.9_x64-setup.exe` — instalador NSIS (2 069 512 B)
  SHA256 `327085E40EF18ED8F7D50FEE118F29140FA87AC3E18A080B17AE2E938AB0CD5F`
- `Guino-Portable_0.1.9_x64.zip` — portable (2 614 182 B; `Guino-Portable\guino.exe` 6 130 688 B, SHA256 `15467BEF68DDE3A46741B9FB07F5D7E5DF1936865B441D449145A37C101B912E`)
  SHA256 `CBF658BF46D5BB20D11FEA68CC35CBBA42F02C56FF5A9F8A35B993418E8F830D`

### Verificado
- `tsc --noEmit`, 49 tests Vitest, `npm run build`, `cargo test`, `cargo clippy --all-targets -- -D warnings` y `npx tauri build`.
- Arranque del portable: proceso vivo y respondiendo, ventana principal oculta y ventana de bandeja creada; una segunda ejecución muestra la barra en su posición habitual.

### Notas
- El instalador no está firmado: SmartScreen puede pedir confirmación.
- Si tenías instalada la extensión de navegador, quedará huérfana (la app ya no la gestiona).
