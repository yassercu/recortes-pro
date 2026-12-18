## guiño 0.2.2

### Novedades
- **Barra flotante plana**: superficie de cristal traslúcido (un solo relleno, desenfoque de fondo y borde de 1 px) sin degradado, sin sombra ni elevación. Hover sin escala, tooltips planos y logo sin sombra. Se ve igual de plana sobre fondos claros y oscuros.
- **Ajustes se cierra al guardar**: tras guardar correctamente, el botón «Guardar» hace un pulso de confirmación, el contenido se desvanece y la ventana se cierra. Si el sistema pide movimiento reducido, se cierra sin animación. Los errores de validación siguen manteniendo la ventana abierta.

### Artefactos
- `guino_0.2.2_x64-setup.exe` — instalador NSIS (2 768 477 B)
- `Guino-Portable_0.2.2_x64.zip` — portable (3 475 554 B)
- `latest.json` — manifiesto que consume el actualizador

### Verificado
- `tsc --noEmit`, 49 tests Vitest, 123 tests Rust, `cargo clippy --all-targets -- -D warnings`, `npm run build` y `npx tauri build` con firma.
- Diseño de la barra comprobado con captura sobre fondo claro y oscuro.
- Cierre de Ajustes tras guardar comprobado en la app real con UI Automation (abierta a los 250 ms por la animación, cerrada a los 2 s).

### Notas
- El instalador no está firmado con certificado de código: SmartScreen puede pedir confirmación.
