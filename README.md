# guiño

Aplicación de escritorio para Windows que captura pantalla, anota, fija imágenes y graba vídeo
con audio del sistema o micrófono, todo desde una barra flotante y atajos globales.

Versión **0.1.9**. Tauri 2 (Rust) + Vite + TypeScript estricto. Interfaz en español, sin telemetría.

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
  tecla Impr Pant pasa a lanzar la captura de región en lugar de la captura de Windows. guiño
  desactiva automáticamente el interruptor de Windows «Usar la tecla Impr Pant para abrir la captura
  de pantalla» y lo restaura al desactivar la opción.
- **Bandeja del sistema** con menú de capturas, grabación, ajustes, «Acerca de guiño» y salida.
  Al iniciar, la app queda en segundo plano: solo el icono de la bandeja, sin ventana. La barra
  flotante aparece con el atajo principal, con un clic en el icono o al abrir la app de nuevo.
- **Asistente de primer arranque**: configura el atajo principal y muestra los atajos de la barra.
- **Acerca de guiño**: versión, creador y copyright, desde la bandeja o desde Ajustes.
- **Actualizaciones contra GitHub**: al iniciar se comprueba (máx. una vez al día) si hay una
  versión más nueva; si la hay, se avisa con una notificación y el item de bandeja pasa a
  «Actualizar a X.Y.Z». En **Ajustes → Actualizaciones** se muestra la versión instalada y el
  resultado de la comprobación siempre con un mensaje. Los instaladores van firmados (minisign)
  y la app verifica la firma antes de instalar.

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
icono de la bandeja (al pasar el ratón) lista los seis atajos.

## Acerca de

Abre **Acerca de guiño** desde el menú de la bandeja o con el botón del final de **Ajustes**.
Muestra la versión instalada (leída en tiempo de ejecución), el creador y el copyright:

- **Creador:** yacodev
- **Versión:** 0.1.9
- **Copyright:** © 2026 yacodev. Todos los derechos reservados.

guiño no envía datos ni comprueba actualizaciones por red.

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
      actions.rs        despacho central de acciones y ventanas (toolbar, ajustes, asistente, acerca de)
      capture/          capturas xcap (pantalla, ventana, región)
      output.rs         portapapeles, autoguardado, historial y miniatura
      annotate.rs       editor y fijado
      ocr.rs            Windows.Media.Ocr
      record/           grabación de vídeo (windows-capture) y audio (WASAPI)
    capabilities/       permisos por ventana
    tauri.conf.json     producto y bundle NSIS
  src/                  frontend (una entrada HTML por ventana)
    toolbar.html        barra flotante principal
    overlay.html        selección de región
    editor.html         editor de anotaciones
    pin.html            imagen fijada
    thumb.html          miniatura flotante
    recbar.html         barra de control de grabación
    settings.html       ajustes
    welcome.html        asistente de primer arranque
    about.html          Acerca de guiño
    lib/                API tipada, iconos, utilidades de atajos
    styles/             tokens de marca y estilos por ventana
  assets/brand/         iconos y logotipos de origen
  docs/SPEC.md          especificación de referencia
```

## Estado

Implementados los lotes 1–5 (base, capturas, edición/OCR, grabación y asistente+empaquetado).
Pendiente: QA manual de la GUI en Windows 11 y firma de código del instalador.
