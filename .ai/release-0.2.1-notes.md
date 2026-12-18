## guiño 0.2.1

### Corregido
- **Botón «Buscar actualizaciones»**: el resultado se leía de un campo equivocado y el mensaje salía como «Ya tienes la última versión (undefined)». Ahora muestra la versión real, la versión nueva disponible o el motivo exacto del fallo.
- **Ajustes comprueba al abrirse**: al abrir Ajustes se muestra directamente el resultado de la comprobación, sin tener que pulsar nada.
- **Item de bandeja «Buscar actualizaciones…»**: cuando no hay actualización pendiente abre Ajustes con el resultado en pantalla (antes solo mostraba una notificación que podía pasar desapercibida). Si hay una actualización pendiente, el item dice «Actualizar a X.Y.Z» y la instala.

### Artefactos
- `guino_0.2.1_x64-setup.exe` — instalador NSIS (2 768 176 B)
- `Guino-Portable_0.2.1_x64.zip` — portable (3 475 257 B)
- `latest.json` — manifiesto que consume el actualizador

### Verificado
- `tsc --noEmit`, 49 tests Vitest, 123 tests Rust, `cargo clippy --all-targets -- -D warnings`, `npm run build` y `npx tauri build` con firma.
- Botón «Buscar actualizaciones» probado en la ventana real (UI Automation): muestra «Ya tienes la última versión (0.2.1)».

### Notas
- El instalador no está firmado con certificado de código: SmartScreen puede pedir confirmación.
