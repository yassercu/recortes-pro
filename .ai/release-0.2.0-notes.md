## guiño 0.2.0

### Novedades
- **Actualizaciones contra GitHub**: al iniciar, la app comprueba (como máximo una vez al día) si hay una versión más nueva. Si la hay, avisa con una notificación y marca el item de la bandeja como «Actualizar a X.Y.Z»; nada se instala sin un clic.
- **Botón «Buscar actualizaciones» en Ajustes**: siempre responde con un mensaje — versión actual, versión nueva disponible o el motivo exacto del fallo. La comprobación tiene límite de 20 s, así que nunca deja al usuario esperando.
- **Instalación firmada**: los instaladores se firman con minisign y la app verifica la firma (y la versión anunciada) antes de instalar. En Windows la app se cierra sola para instalar.
- **Arranque en segundo plano**: al abrir la app solo aparece el icono de la bandeja, sin ventana. La barra se muestra con el atajo principal, con un clic en el icono o al abrir la app de nuevo.

### Artefactos
- `guino_0.2.0_x64-setup.exe` — instalador NSIS (2 766 983 B)
- `Guino-Portable_0.2.0_x64.zip` — portable (3 475 180 B)
- `latest.json` — manifiesto que consume el actualizador

### Verificado
- `tsc --noEmit`, 49 tests Vitest, 123 tests Rust, `cargo clippy --all-targets -- -D warnings`, `npm run build` y `npx tauri build` con firma.
- Prueba real del flujo completo contra un servidor local: comprobación → descarga → verificación de firma → instalación. La firma se rechaza si la versión anunciada no coincide con la firmada.
- La versión instalada arranca en segundo plano (ventana principal oculta, icono en la bandeja).

### Notas
- El instalador no está firmado con certificado de código: SmartScreen puede pedir confirmación.
- La clave privada de minisign está fuera del repositorio; sin ella no se pueden publicar actualizaciones.
