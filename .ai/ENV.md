# Entorno y verificación

Sin secretos: solo nombres de variables y rutas.

## Local

```powershell
npm install
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && npx tauri dev'
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && npx tauri build'
```

El `release` usa `lto = true`, `codegen-units = 1`, `opt-level = "s"`, `strip = true`.
Salida NSIS: `src-tauri/target/release/bundle/nsis/`.

## Verificación obligatoria

```powershell
cd src-tauri
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && cargo clippy --all-targets -- -D warnings'
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && cargo test'
cd ..
npx tsc --noEmit
npm test
npm run build
```

## Variables de entorno

- `LOCALAPPDATA` — destino de la extensión copiada (`RecortesPro\extension`).
- `ProgramFiles`, `ProgramFiles(x86)` — pistas de instalación de navegadores.
- `USERPROFILE` — carpeta de capturas por defecto.

## Producción

| Dato | Valor |
|---|---|
| Host | — (app de escritorio, sin backend) |
| Ruta | instalador NSIS por usuario (`currentUser`) |
| Servicio / contenedor | — |
| URL | esquema `guino://` (alias heredado `recortes://`) |
| Healthcheck | — |
| Deploy | publicar el `.exe` del instalador + firma de código |
| Logs | consola oculta en release; errores vía `eprintln!` |
