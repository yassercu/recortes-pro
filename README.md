# guiño

Aplicación de escritorio para Windows que captura pantalla, anota, fija imágenes y graba vídeo
con audio del sistema o micrófono, todo desde una barra flotante y atajos globales.

Tauri 2 (Rust) + Vite + TypeScript estricto. Interfaz en español, sin telemetría.

<p align="center">
  <img src="docs/preview/hero.png" alt="Barra flotante de guiño sobre el escritorio" width="100%">
</p>

## Vista previa

**Selección de región** con pantalla congelada, lupa 8×, medidas y color del píxel:

![Selección de región](docs/preview/overlay.png)

**Editor de anotaciones** con flechas, formas, pasos numerados y deshacer:

![Editor](docs/preview/editor.png)

| Ajustes y atajos | Asistente de primer arranque |
| --- | --- |
| ![Ajustes](docs/preview/settings.png) | ![Asistente](docs/preview/welcome.png) |

| Miniatura tras capturar | Barra de grabación |
| --- | --- |
| ![Miniatura](docs/preview/thumb.png) | ![Grabación](docs/preview/recbar.png) |

## Características

- **Capturas**: región (overlay con lupa 8×, rejilla de píxeles y color bajo el cursor),
  ventana y pantalla completa (monitor bajo el cursor o todos unidos).
- **Edición rápida en la selección**: antes de guardar, la barra de la captura permite
  **censurar** con bloque sólido, desenfoque (fuerte: oculta texto y caras) o pixelado, señalar con
  flecha, marcar con rectángulo, desenfocar (suave), recortar de nuevo e insertar un emoji o una
  imagen, con deshacer.
- **Salida**: copia al portapapeles y guardado PNG/JPG en `%USERPROFILE%\Pictures\guiño`
  con plantilla de nombre configurable, más miniatura flotante 5 s con acciones. Abrir el
  editor, fijar u OCR no guardan nada por su cuenta: solo se escribe al pulsar Guardar.
- **Editor de anotaciones**: flecha, rectángulo, elipse, línea, lápiz, resaltador, texto, pasos
  numerados, pixelado/desenfoque, **censurar** (bloque sólido, desenfoque fuerte o pixelado),
  **stickers** (emoji o imagen), recorte, deshacer/rehacer, color y grosor. Al reeditar una captura ya guardada ofrece
  **Guardar copia** o **Reemplazar original**.
- **Fijar en pantalla**: ventana sin bordes siempre visible, arrastrable, zoom con rueda.
- **OCR**: `Windows.Media.Ocr` sobre la última captura, texto al portapapeles.
- **Grabación**: MP4 H.264 de región, ventana o monitor; audio sin sonido, sistema (WASAPI
  loopback), micrófono o ambos; 30/60 fps; barra de control con pausa y parada.
- **Impr Pant opcional**: activa «Usar Impr Pant para capturar» en **Ajustes → Sistema** y la
  tecla Impr Pant pasa a lanzar la captura de región en lugar de la captura de Windows.
- **Bandeja del sistema** con menú de capturas, grabación, ajustes, integración con navegador y salida.
- **Enlaces profundos** `guino://capture?mode=region|window|fullscreen|record|toolbar|settings`
  (también acepta el antiguo `recortes://`).
- **Asistente de primer arranque**: atajo principal, detección de navegadores Chromium e
  instalación guiada del lanzador (extensión MV3).

## Atajos globales

| Acción                    | Atajo por defecto |
| ------------------------- | ----------------- |
| Mostrar la barra          | `Ctrl+Alt+S`      |
| Capturar región           | `Ctrl+Alt+C`      |
| Capturar ventana          | `Ctrl+Alt+V`      |
| Pantalla completa         | `Ctrl+Alt+T`      |
| Grabar / detener          | `Ctrl+Alt+G`      |
| Parar grabación           | `Ctrl+Alt+P`      |
| Ocultar la barra          | `Esc`             |

Además, **Ajustes → Sistema → Usar Impr Pant para capturar** (desactivado por defecto) registra
Impr Pant como atajo extra de captura de región; si Windows ya lo tiene tomado, guiño lo anota
en el log y el resto de atajos siguen funcionando.

Todos se pueden cambiar en **Ajustes → Atajos globales** (haz clic en el atajo y pulsa la
combinación). El menú de la bandeja muestra cada atajo junto a su acción, y el tooltip del
icono de la bandeja (al pasar el ratón) lista los seis atajos. Dentro del navegador, la
extensión sugiere `Alt+Shift+C/V/T` y `Ctrl+Shift+G`; se reasignan en
`chrome://extensions/shortcuts`.

## Extensión de navegador

El lanzador vive en `extension/` (Manifest V3) y abre `guino://` desde el popup. Su ID es fijo
(`ahnlnofohkmhbiifnhebkipdknmpoban`) porque `manifest.json` incluye una `key` pública.

1. **Asistente** (recomendado): al primer arranque, o desde **Ajustes → Integración con navegadores**
   o la bandeja (**Integrar con navegador…**), elige el navegador y pulsa *Agregar acceso directo*.
   guiño copia la carpeta a `%LOCALAPPDATA%\RecortesPro\extension`, abre la página de
   extensiones y deja la ruta en el portapapeles.
2. En el navegador: activa **Modo de desarrollador**, pulsa **Cargar descomprimida** y elige la
   ruta copiada.
3. Opcional: marca **Sin aviso** en el asistente para que Chromium no pregunte «¿Abrir guiño?».
   Se escribe la política `AutoLaunchProtocolsFromOrigins` (protocolos `guino` y `recortes`) en
   `HKCU\Software\Policies\{Google\Chrome|Microsoft\Edge|BraveSoftware\Brave|Chromium}`. Chrome
   la mostrará como *administrado por la organización*; Vivaldi y Opera no admiten políticas y
   mantienen el aviso del sistema.

Detalles y resolución de problemas: [`extension/README.md`](extension/README.md).

## Requisitos

- Windows 10 2004+ / Windows 11 (x64).
- Node.js 20+ y Rust 1.90+.
- Visual Studio Build Tools 2022 con la carga **Desarrollo para el escritorio con C++**
  (`link.exe` no está en el PATH por defecto).

## Compilar y ejecutar

`link.exe` no está en el PATH: ejecuta los comandos de Cargo y Tauri dentro del entorno de
Visual Studio.

```powershell
# desarrollo
npm install
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && npx tauri dev'

# instalador NSIS (target\release\bundle\nsis)
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && npx tauri build'
```

Comprobaciones:

```powershell
cmd /c '"C:\...\vcvars64.bat" && cargo clippy --all-targets -- -D warnings'
cmd /c '"C:\...\vcvars64.bat" && cargo test'
npx tsc --noEmit
npm test
npm run build
```

El perfil `release` usa `lto = true`, `codegen-units = 1`, `opt-level = "s"` y `strip = true`.
El instalador NSIS es por usuario (`currentUser`), en español, e instala WebView2 con el
bootstrapper si falta. El producto se llama `guiño`; el binario es `guino.exe` (ASCII) y el
instalador `guiño_<versión>_x64-setup.exe`.

## Estructura

```
recortes-pro/
  src-tauri/
    src/
      lib.rs            builder de Tauri, plugins, comandos, primer arranque
      settings.rs       Settings (serde) + load/save con tauri-plugin-store
      shortcuts.rs      registro de atajos globales desde Settings
      tray.rs           icono y menú de bandeja
      deeplink.rs       parser de guino:// (con alias recortes://)
      actions.rs        despacho central de acciones y ventanas (toolbar, ajustes, asistente)
      browser.rs        detección de navegadores, extensión y políticas de protocolo
      capture/          capturas xcap (pantalla, ventana, región)
      output.rs         portapapeles, autoguardado, historial y miniatura
      annotate.rs       editor y fijado
      ocr.rs            Windows.Media.Ocr
      record/           grabación de vídeo (windows-capture) y audio (WASAPI)
    capabilities/       permisos por ventana
    tauri.conf.json     producto, recursos y bundle NSIS
  src/                  frontend (una entrada HTML por ventana)
    toolbar.html        barra flotante principal
    overlay.html        selección de región
    editor.html         editor de anotaciones
    pin.html            imagen fijada
    thumb.html          miniatura flotante
    recbar.html         barra de control de grabación
    settings.html       ajustes
    welcome.html        asistente de primer arranque
    lib/                API tipada, iconos, utilidades de atajos
    styles/             tokens de marca y estilos por ventana
  extension/            lanzador MV3 (manifest con `key` fija)
  assets/brand/         iconos y logotipos de origen
  docs/SPEC.md          especificación de referencia
```

## Estado

Implementados los lotes 1–5 (base, capturas, edición/OCR, grabación y asistente+empaquetado).
Pendiente: QA manual de la GUI en Windows 11, firma de código del instalador y publicación de la
extensión en Chrome Web Store.
