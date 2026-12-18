# guiño — Spec (source of truth for all batches)

Windows-only screenshot + screen recorder. Tauri 2 (Rust backend) + Vite + vanilla TypeScript (strict, no `any`) frontend.
UI language: Spanish. Code/comments: English.

## Brand
- Product name: `guiño` (lowercase, with `ñ`) everywhere it is user-facing. The binary is `guino.exe` because `ñ` is not valid in executable names.
- Colors: dark `#14201B`, accent lime `#C9F458`, white `#FFFFFF`. Glass dark surfaces (rgba(20,32,27,.85) + backdrop blur), radius 14px, subtle shadows.
- Assets (copy into repo `assets/brand/`): `C:\Users\yconf\Pictures\previos\files\{icono.ico,icono.svg,logo.svg,logo-fondo-oscuro.svg,icono-1024.png}`.
- App icons: `npx tauri icon assets/brand/icono-1024.png`.
- Motion: 150–250ms ease-out transitions, toolbar slide/fade-in, button hover scale 1.05, respects `prefers-reduced-motion`.

## Architecture
```
recortes-pro/
  src-tauri/src/
    main.rs / lib.rs        app builder, plugin wiring
    settings.rs             Settings struct (serde) + load/save via tauri-plugin-store
    shortcuts.rs            register/unregister global hotkeys from Settings
    tray.rs                 tray icon + menu
    capture/{mod,screen,window,region}.rs   xcap still captures
    output.rs               clipboard + autosave (filename template) + history
    ocr.rs                  Windows.Media.Ocr
    record/{mod,video,audio}.rs  windows-capture VideoEncoder + cpal WASAPI loopback/mic
  src/ (frontend, one HTML entry per window)
    toolbar.html   floating bar (main window)
    overlay.html   region selection per monitor (freeze-frame + magnifier + coords)
    editor.html    annotation editor
    pin.html       pinned image window
    settings.html  settings
    welcome.html   first-run wizard (hotkey + cheat sheet)
    about.html     "Acerca de guiño" dialog (version read at runtime, publisher, copyright)
    styles/        shared tokens.css
```

## Features (v1)
1. Floating toolbar (frameless, transparent, always-on-top, skipTaskbar, draggable, ~ 460x64): buttons Región, Ventana, Pantalla completa, Grabar (toggle audio: none / sistema / micrófono / ambos), Retardo (0/3/5/10 s), Ajustes, Cerrar(hide). Esc hides.
2. Captures: region (freeze-frame overlay per monitor, magnifier 8x with pixel grid, W×H + coordinates, color hex under cursor, Esc cancels, Enter/doubleclick confirms), window (list windows with thumbnails or hover-highlight pick), fullscreen (monitor under cursor or all). The region mini-bar also does quick edits before confirming: censurar (menu with solid block, defocus —strong enough to hide text and make faces indistinguishable— or pixelate), señalar (arrow), marcar (rectangle), desenfocar (soft blur, fixed 12 px radius; use censurar to hide data), recortar (redo selection) and insert emoji/image stickers, with undo. Shapes are flattened into the captured PNG at physical resolution.
3. After capture: Copiar copies to the clipboard without writing a file; Guardar writes PNG to the folder (default `%USERPROFILE%\Pictures\guiño`, template `Captura_{yyyy}-{MM}-{dd}_{HH}{mm}{ss}`) and copies it when the setting allows; Enter = both. Editar/Fijar/OCR hand the image over without saving anything. Floating thumbnail toast (bottom-right, 5 s) with actions: Editar, Fijar, Copiar, OCR, Abrir carpeta.
4. Editor: arrow, rectangle, ellipse, line, pen, highlighter, text, numbered step, pixelate/blur, censor (menu with solid block, defocus or pixelate), stickers (emoji or image), crop, undo/redo, color + stroke width, copy/save; the toolbar wraps so the action buttons stay reachable on narrow windows. Re-editing an already saved capture offers "Guardar copia" (new file) or "Reemplazar original" (overwrites it).
5. Pin: frameless always-on-top image window, drag, wheel zoom, opacity, close with Esc/double-click.
6. OCR: Windows.Media.Ocr → text copied to clipboard + notification; error message if no OCR language pack.
7. Recording: region/monitor/window to MP4 H.264 (windows-capture VideoEncoder), audio none/system (WASAPI loopback via cpal)/mic/both (mixed), 30/60 fps, small recording control bar (timer, pause?, stop) excluded from capture where possible.
8. Global hotkeys (configurable, defaults): `Ctrl+Alt+S` show toolbar, `Ctrl+Alt+C` region, `Ctrl+Alt+V` window, `Ctrl+Alt+T` fullscreen, `Ctrl+Alt+G` start/stop recording, `Ctrl+Alt+P` stop recording. PrintScreen is left free by default and Win+Shift+S stays untouched; the opt-in `replacePrintScreen` setting adds PrintScreen as a second region-capture accelerator. Turning it on also switches off Windows' own Print Screen snipping switch (`PrintScreenKeyForSnippingEnabled` under `HKCU\Control Panel\Keyboard`); turning it off restores the original value.
9. Settings: hotkeys (capture key combo UI), save folder, filename template, format PNG/JPG, copy-to-clipboard, show thumbnail, sound, autostart, opt-in PrintScreen capture (`replacePrintScreen`, default false), default audio mode, fps, theme accent; persisted with tauri-plugin-store (`settings.json`).
10. Tray icon (menu: capture modes, record, settings, "Acerca de guiño", quit). The app starts in the background: `main` is created hidden and only the tray icon is visible, so the toolbar appears on demand (main hotkey, tray click or a second launch). Single instance: a second launch only shows the toolbar. Autostart optional.
11. No custom URL scheme is registered and no deep links are handled.
12. First run (`settings.firstRunDone=false`): welcome wizard with two steps: main hotkey, then a cheat sheet of the toolbar shortcuts. It installs nothing else.
13. About (`about` window, opened from the tray item and from the button at the end of Settings): logo, name, version read at runtime with `getVersion()`, short description, creator yacodev, platform, identifier, `© 2026 yacodev. Todos los derechos reservados.`, Cerrar and Esc. No network calls, no telemetry.
14. Updates (`tauri-plugin-updater`, GitHub Releases): on startup the app checks `https://github.com/yassercu/recortes-pro/releases/latest/download/latest.json` at most once every 24 h; a newer version only notifies and relabels the tray item to "Actualizar a X.Y.Z" (never installs without a click). The Settings card shows the installed version and checks on open; the button always ends with a message (up to date, new version, or the failure reason). Requests time out after 20 s. Installers are signed with minisign and the app verifies the signature and the announced version before installing. On Windows the app exits while the NSIS installer runs.

## Key crates (verify with `cargo add`)
tauri 2.13 (features tray-icon, image-png), tauri-plugin-{global-shortcut,single-instance,autostart,clipboard-manager,store,dialog,notification,opener,updater}, xcap 0.10, windows-capture 2.x, cpal, image, chrono, serde, thiserror, url, windows (Media_Ocr, Graphics_Imaging, Storage_Streams, Globalization, Foundation, Foundation_Collections, Win32_UI_WindowsAndMessaging).

## Build env
MSVC link.exe is not on PATH: run builds inside VS dev env, e.g.
`cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && cargo build'` (from src-tauri).
Tauri CLI via npm devDependency `@tauri-apps/cli` (`npx tauri ...`).

## Quality rules
No `unwrap()` in non-test code paths that can fail at runtime → `thiserror` errors mapped to String for commands. No `any` in TS. Small modules. `cargo clippy -- -D warnings`, `cargo test`, `npx tsc --noEmit`, `npm run build` must pass.
