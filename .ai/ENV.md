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

- `USERPROFILE` — carpeta de capturas por defecto.
- `TAURI_SIGNING_PRIVATE_KEY` — clave privada minisign del updater. `tauri build` acepta la
  **ruta**; `tauri signer sign` exige el **contenido** (base64) del fichero.
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` — contraseña de la clave privada.
- `GUINO_UPDATE_ENDPOINT` — (solo pruebas) sustituye el endpoint del updater. En builds
  *release* solo se aceptan URLs `https`; en *debug* se permite `http` con un aviso.
- `GUINO_UPDATE_AUTOINSTALL` — (solo `debug_assertions`) instala sin clic al detectar
  actualización. **No existe en builds release.**

## Firmar y publicar una versión con updater

```powershell
# 1. Compilar y firmar (la clave está fuera del repo, ver abajo)
$env:TAURI_SIGNING_PRIVATE_KEY='C:\Users\yconf\infra\secrets\guino-updater.key'
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD=(Get-Content 'C:\Users\yconf\infra\secrets\guino-updater.key.password' -Raw)
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && npx tauri build'

# 2. Copia ASCII del instalador y firma ligada a la versión anunciada
npx tauri signer sign 'release\guino_X.Y.Z_x64-setup.exe' --app-version X.Y.Z

# 3. latest.json con { version, notes, pub_date, platforms["windows-x86_64"].{signature,url} }
#    y publicar instalador + zip portable + latest.json en el release.
```

**Clave del updater**: par minisign en `C:\Users\yconf\infra\secrets\guino-updater.key{,.pub}`
y la contraseña en `guino-updater.key.password`. **Fuera del repositorio a propósito.**
Sin la privada no se pueden publicar actualizaciones para los ya instalados; la pública está
en `tauri.conf.json` (`plugins.updater.pubkey`).

**Ojo con la versión firmada**: el `.sig` lleva la versión dentro. Si `latest.json` anuncia una
versión distinta de la firmada, la app rechaza la actualización (a propósito).

## Producción

| Dato | Valor |
|---|---|
| Host | — (app de escritorio, sin backend) |
| Ruta | instalador NSIS por usuario (`currentUser`) |
| Servicio / contenedor | — |
| URL | — (sin esquema de URL desde 0.1.9) |
| Healthcheck | — |
| Deploy | publicar el `.exe` del instalador + firma de código |
| Logs | consola oculta en release; errores vía `eprintln!` |
