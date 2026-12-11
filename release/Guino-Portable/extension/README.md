# guiño — Lanzador (extensión de Chromium)

Extensión MV3 que abre la app de escritorio **guiño** desde el navegador
mediante enlaces `guino://capture?mode=…`. Incluye atajos globales y un popup
compacto con las cuatro acciones principales (Región, Ventana, Pantalla completa
y Grabar).

## Instalación (Chrome / Edge / Brave / Opera / Vivaldi)

1. Abre la página de extensiones del navegador:
   - Chrome: `chrome://extensions`
   - Edge: `edge://extensions`
   - Brave: `brave://extensions`
   - Opera: `opera://extensions`
   - Vivaldi: `vivaldi://extensions`
2. Activa **Modo de desarrollador** (interruptor superior derecho).
3. Pulsa **Cargar descomprimida** y elige esta carpeta `extension/`.
4. Fija la extensión en la barra de herramientas para tener el lanzador a mano.

El ID de esta instalación es fijo (`ahnlnofohkmhbiifnhebkipdknmpoban`) porque el
`manifest.json` incluye una clave pública `key`; reinstalar la misma carpeta
conserva el ID. Si esa clave se regenera, la app de escritorio debe actualizar el
ID (la carpeta `extension/` se copia a `%LOCALAPPDATA%\RecortesPro\extension`).

## Atajos de teclado

| Acción              | Atajo sugerido   |
| ------------------- | ---------------- |
| Abrir el lanzador   | `Ctrl+Shift+Y`   |
| Capturar región     | `Alt+Shift+R`    |
| Capturar ventana    | `Alt+Shift+W`    |
| Pantalla completa   | `Alt+Shift+F`    |
| Grabar (iniciar/parar) | sin atajo asignado |

Chrome solo permite **4 atajos sugeridos** por extensión, por eso "Grabar" llega
sin tecla: se puede asignar a mano.

Para cambiarlos: `chrome://extensions/shortcuts` (o el enlace
**Configurar atajos** del popup). Si un atajo aparece como no válido, choca con
otro del navegador o del sistema; elige otra combinación. Evita `PrintScreen` y
`Win+Shift+S`, que ya usa Windows.

## Evitar el aviso «¿Abrir guiño?»

Al pulsar un botón, Chromium muestra una confirmación antes de lanzar el esquema
`guino://` (la app también acepta el antiguo `recortes://`). Opciones para no verla:

1. **Simple:** en el diálogo, marca *«Recordar mi elección para enlaces de este
   tipo»* / *«Permitir siempre…»* y acepta. Chrome recuerda la decisión para el
   origen de la extensión.
2. **Administrada (recomendada, sin clics):** aplica la política
   `AutoLaunchProtocolsFromOrigins` con el origen
   `chrome-extension://ahnlnofohkmhbiifnhebkipdknmpoban` y los protocolos
   `guino` y `recortes`. En Windows se despliega por GPO/registro en
   `SOFTWARE\Policies\Google\Chrome\AutoLaunchProtocolsFromOrigins` (o el
   equivalente de Edge/Brave). El asistente de primer arranque de guiño
   puede aplicarla por ti.

## Solución de problemas

- **No pasa nada al pulsar un botón:** comprueba que guiño está instalado
  y registra el esquema `guino://` (el instalador lo hace). Revisa la consola
  del service worker en `chrome://extensions` → *Errores*.
- **El atajo no responde:** otro programa lo está capturando. Cambia el atajo en
  `chrome://extensions/shortcuts`.
- **La extensión aparece deshabilitada / ID distinto:** la carpeta se cargó
  desde otra ruta o se editó la clave `key`. Recarga desde la carpeta original.
