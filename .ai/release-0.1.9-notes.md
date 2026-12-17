## guiño 0.1.9

### Cambios
- **Retirada la integración con navegadores**: desaparecen la extensión, el esquema `guino://`/`recortes://` y el deep link. El inicio de sesión y la barra siguen funcionando igual.
- **Nueva ventana «Acerca de guiño»** desde la bandeja y desde Ajustes: logo, versión leída en tiempo de ejecución, descripción, creador, identificador y copyright. Sin telemetría ni llamadas de red.
- **Creador: yacodev** (antes ISLA360) en el binario, el instalador y la documentación.
- **«Usar Impr Pant para capturar»** ahora desactiva automáticamente la tecla de captura de Windows cuando se activa y la restaura al desactivarla.
- **Barra de edición rápida**: botón «Desenfocar» (suave, mismo efecto que el editor), añadido en 0.1.8.
- Asistente de primer arranque con dos pasos (atajo principal y chuleta de atajos).

### Artefactos
- `guino_0.1.9_x64-setup.exe` — instalador NSIS (2 068 936 B)
  SHA256 `C0F93B8F466D8C024AD384C67A499DBD1E1F49019164665326FBCE78E9259BC8`
- `Guino-Portable_0.1.9_x64.zip` — portable (2 614 155 B)
  SHA256 `B38D064A262AAB052512C6B3A5B2FD42DDEC76C54AFC95AD507E6D64B67C83EF`

### Notas
- El instalador no está firmado: SmartScreen puede pedir confirmación.
- Si tenías instalada la extensión de navegador, quedará huérfana (la app ya no la gestiona).
