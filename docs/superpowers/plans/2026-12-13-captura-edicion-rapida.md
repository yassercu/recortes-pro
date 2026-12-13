# Edición rápida en la captura (overlay) — Plan de implementación

> **For agentic workers:** implementar tarea por tarea. Cada tarea termina con tests y commit.

**Goal:** Permitir censurar, señalar, marcar, recortar e insertar emoji/imagen directamente en la barra de la selección de región, antes de guardar, sin entrar al editor; y no auto-guardar la captura al elegir Editar/Fijar/OCR.

**Architecture:** Se reutiliza el núcleo del editor (`src/editor/model.ts`, `render.ts`, `tools.ts`) en el overlay. Las formas se guardan en píxeles físicos del frame congelado; al confirmar se aplana el recorte + formas en un PNG y se envía a Rust con un comando nuevo. Se añaden dos formas nuevas (`redact`, `sticker`) que sirven al editor y al overlay.

**Tech Stack:** Tauri 2, Rust, Vite/TS estricto, Canvas 2D.

**Spec:** este documento + `docs/SPEC.md`.

## Global Constraints
- UI en español, código/comentarios en inglés. Sin `any`. Tests reales antes de dar por hecho.
- Build con `cmd /c '\"...vcvars64.bat\" && cargo ...'` desde `src-tauri`.
- No romper el flujo actual del editor ni los atajos.
- La captura NO se guarda automáticamente por Editar/Fijar/OCR.

## Review Focus
- Recorte con DPI/escala: formas en píxeles físicos deben alinear con el recorte exportado.
- Multi-monitor: cada overlay aplana solo el frame de su monitor.
- Emoji en export: el glifo debe renderizar nítido y no deformarse al escalar.
- Imagen externa: ruta con espacios/acentos y formatos no soportados.
- Editar sin guardar: Fijar/OCR no deben crear archivos.

---

### Task 1: Forma `redact` (censurar = bloque opaco) y `sticker` (emoji/imagen)

**Files:** `src/editor/model.ts`, `src/editor/render.ts`, `src/editor/tools.ts`, `src/editor/model.test.ts`
**Interfaces (Produces):**
- `RedactShape { kind: "redact"; rect: Rect; color: string }` (color por defecto `#000000`).
- `StickerShape { kind: "sticker"; rect: Rect; glyph: string; src: string | null }` — `glyph` para emoji, `src` para imagen (data URL o asset URL); si `src` no es null se pinta la imagen, si no el glifo.
- `createDragShape("redact", ...)`, `createStickerShape(rect, glyph|src)`.
- `drawShape` pinta `redact` como `fillRect` opaco (sin borde) y `sticker` con `drawImage` o `fillText`.
- `shapeBounds/hitTest/translate/scale` tratan ambas como cajas.
- ToolName añade `"redact"`; `crop` no cambia.

**Steps:** test de bounds/hit/translate/scale de `redact` y `sticker` → implementar → `npx tsc --noEmit` y `npm test` → commit.

### Task 2: Editor — botón «Censurar», stickers y guardado Copia/Reemplazar

**Files:** `src/editor.html`, `src/editor/main.ts`, `src/lib/api.ts`, `src-tauri/src/annotate.rs`, `src-tauri/src/output.rs`, `src-tauri/src/lib.rs`
**Interfaces:**
- Editor: botón `data-tool="redact"` ("Censurar") y botón "Sticker" que abre un popover con emojis integrados + "Elegir imagen…" (`dialog.open` + `convertFileSrc`).
- Rust: `OutputState` guarda `id -> PathBuf` al entregar; comando `get_capture_path(id) -> Option<String>`.
- `SaveMode` añade `Replace`; `save_edited` con `Replace` escribe sobre la ruta original (si no existe, error claro).
- `save_edited` `Save` sigue creando archivo nuevo (copia).
- Editor: si `get_capture_path(id)` devuelve ruta, muestra "Guardar copia" (Save) y "Reemplazar original" (Replace); si no, solo "Guardar".

**Steps:** tests Rust de `SaveMode::parse`/`Replace` (ruta y overwrite) → UI → verificación → commit.

### Task 3: Overlay — barra con edición rápida + aplanado

**Files:** `src/overlay.html`, `src/overlay.ts`, `src/styles/overlay.css`, `src-tauri/src/capture/mod.rs`, `src-tauri/src/lib.rs`, `src/lib/api.ts`
**Interfaces:**
- Barra `mini`: grupo nuevo con `Censurar`, `Señalar`, `Marcar`, `Recortar`, `Emoji`, y `Deshacer`.
- El overlay mantiene `shapes: Shape[]` (coords físicas) y `tool: "none" | "redact" | "arrow" | "rectangle" | "sticker" | "select"`; arrastrar crea/edita formas dentro de la selección; se dibujan con el mismo `drawShape` (view: physical→CSS).
- Al confirmar: `flattenSelection()` recorta el frame + pinta formas a escala 1 → PNG bytes → nuevo comando `finish_region_edited(monitor, png, intent, post)`.
- Rust: `finish_region_edited` decodifica PNG, ejecuta el pipeline de salida (guardar/copiar/handoff), y aplica `post` sin guardar para Editar/Fijar/OCR.
- `CaptureIntent` añade `Handoff` (ni guarda ni copia; solo registra para el post).

**Steps:** tests de aplanado (shape dentro/fuera del recorte) → implementar → verificación → commit.

### Task 4: Flujo sin auto-guardado

**Files:** `src/overlay.ts`, `src-tauri/src/capture/mod.rs`, `src-tauri/src/annotate.rs`
**Interfaces:**
- Editar/Fijar/OCR usan `CaptureIntent::Handoff` (no crean archivo).
- Copiar = `Copy` (solo portapapeles); Guardar = `Save`; Enter = `Both`.
- El editor, si la captura no tiene ruta, guarda con `Save`; si tiene, ofrece Copia/Reemplazar.

**Steps:** tests de intents → implementar → verificación → commit.

### Task 5: Versión, docs, build y release 0.1.4

**Files:** `src-tauri/tauri.conf.json`, `package.json`, `src-tauri/Cargo.toml`, `README.md`, `docs/SPEC.md`, `.ai/STATE.md`
**Steps:** bump 0.1.4 → docs → `npm run build`/`cargo test` → `npx tauri build` → release/ → commit/push/release GitHub v0.1.4.
