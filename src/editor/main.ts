/**
 * Annotation editor window (SPEC §4).
 *
 * The window is created by the Rust side as `editor-<capture id>`; the page owns the
 * whole editing experience: tools, colours, history, zoom and the export pipeline.
 */
import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  getCapturePath,
  getCapturePng,
  openPin,
  registerEdited,
  runOcr,
  saveEdited,
  type SaveMode,
} from "../lib/api";
import { mountIcons } from "../lib/icons";
import { isRedactMode, redactModeLabel } from "../overlay-edit";
import { History } from "./history";
import {
  EMPTY_STATE,
  createStickerShape,
  createTextShape,
  findShape,
  intersectRect,
  translateShape,
  withShape,
  withoutShape,
  type EditorState,
  type Point,
  type Rect,
  type RedactMode,
  type Shape,
  type TextShape,
  type ToolName,
} from "./model";
import { drawScene, preloadSticker, renderFlattened } from "./render";
import { ToolController, type ToolContext } from "./tools";

const COLORS: readonly string[] = ["#C9F458", "#FF5A5F", "#FFD43B", "#4DA3FF", "#FFFFFF", "#000000"];
const DEFAULT_COLOR = COLORS[0] ?? "#C9F458";
const DEFAULT_WIDTH = 4;
const MIN_ZOOM = 0.05;
const MAX_ZOOM = 16;
const ZOOM_STEP = 1.15;
/** A fresh sticker spans 35 % of the image width and 18 % of its height. */
const STICKER_WIDTH_RATIO = 0.35;
const STICKER_HEIGHT_RATIO = 0.18;
const STICKER_MIN_HEIGHT = 24;

const HINTS: Readonly<Record<ToolName, string>> = {
  select: "Haz clic para seleccionar · arrastra para mover · Del borra",
  arrow: "Arrastra para dibujar una flecha",
  rectangle: "Arrastra para dibujar un rectángulo",
  ellipse: "Arrastra para dibujar una elipse",
  line: "Arrastra para dibujar una línea",
  pen: "Dibuja a mano alzada",
  highlighter: "Arrastra para resaltar (se multiplica con la imagen)",
  text: "Haz clic y escribe · Ctrl+Enter termina",
  step: "Haz clic para añadir un paso numerado",
  pixelate: "Arrastra sobre la zona que quieres pixelar",
  blur: "Arrastra sobre la zona que quieres desenfocar",
  redact: "Arrastra para censurar la zona: el desenfoque fuerte oculta texto y caras",
  crop: "Arrastra el área que quieres conservar",
};

function byId<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (node === null) {
    throw new Error(`Elemento #${id} no encontrado en editor.html`);
  }
  return node as T;
}

function logError(scope: string, error: unknown): void {
  console.error(`[editor] ${scope}`, error);
}

const stage = byId<HTMLCanvasElement>("stage");
const stageWrap = byId<HTMLDivElement>("stage-wrap");
const textInput = byId<HTMLTextAreaElement>("text-input");
const toastNode = byId<HTMLDivElement>("toast");
const zoomLabel = byId<HTMLSpanElement>("zoom-label");
const statusSize = byId<HTMLSpanElement>("status-size");
const statusHint = byId<HTMLSpanElement>("status-hint");
const undoButton = byId<HTMLButtonElement>("btn-undo");
const redoButton = byId<HTMLButtonElement>("btn-redo");
const replaceButton = byId<HTMLButtonElement>("btn-replace");
const saveLabel = byId<HTMLSpanElement>("save-label");
const stickerButton = byId<HTMLButtonElement>("btn-sticker");
const stickerPopover = byId<HTMLDivElement>("sticker-popover");
const censorButton = byId<HTMLButtonElement>("btn-censor");
const censorPopover = byId<HTMLDivElement>("censor-popover");

const context2d = stage.getContext("2d");
if (context2d === null) {
  throw new Error("El editor no puede crear un contexto 2D");
}
const ctx: CanvasRenderingContext2D = context2d;

let captureId = 0;
let baseCanvas: HTMLCanvasElement = document.createElement("canvas");
let baseWidth = 1;
let baseHeight = 1;
let state: EditorState = EMPTY_STATE;
const history = new History<EditorState>(80);
let selectedId: string | null = null;
let tool: ToolName = "select";
let color = DEFAULT_COLOR;
let strokeWidth = DEFAULT_WIDTH;
let redactMode: RedactMode = "solid";
let view = { scale: 1, offsetX: 0, offsetY: 0 };
let draft: Shape | null = null;
let previewState: EditorState | null = null;
let cropPreview: Rect | null = null;
let pendingText: TextShape | null = null;
let busy = false;

/* --- Rendering ---------------------------------------------------------- */

function render(): void {
  const ratio = window.devicePixelRatio > 0 ? window.devicePixelRatio : 1;
  ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
  drawScene(ctx, {
    base: baseCanvas,
    baseWidth,
    baseHeight,
    shapes: previewState?.shapes ?? state.shapes,
    view,
    selectedId,
    draft,
    crop: cropPreview,
  });
}

function resizeCanvas(): void {
  const ratio = window.devicePixelRatio > 0 ? window.devicePixelRatio : 1;
  const width = Math.max(1, stageWrap.clientWidth);
  const height = Math.max(1, stageWrap.clientHeight);
  stage.width = Math.round(width * ratio);
  stage.height = Math.round(height * ratio);
  stage.style.width = `${width}px`;
  stage.style.height = `${height}px`;
  render();
}

function fitView(): void {
  const width = Math.max(1, stageWrap.clientWidth);
  const height = Math.max(1, stageWrap.clientHeight);
  const scale = Math.max(Math.min(width / baseWidth, height / baseHeight, 1), MIN_ZOOM);
  view = {
    scale,
    offsetX: (width - baseWidth * scale) / 2,
    offsetY: (height - baseHeight * scale) / 2,
  };
  render();
  updateZoomLabel();
}

function updateZoomLabel(): void {
  zoomLabel.textContent = `${Math.round(view.scale * 100)} %`;
}

function setZoom(nextScale: number, anchor: Point): void {
  const scale = Math.min(Math.max(nextScale, MIN_ZOOM), MAX_ZOOM);
  const imagePoint = {
    x: (anchor.x - view.offsetX) / view.scale,
    y: (anchor.y - view.offsetY) / view.scale,
  };
  view = {
    scale,
    offsetX: anchor.x - imagePoint.x * scale,
    offsetY: anchor.y - imagePoint.y * scale,
  };
  render();
  updateZoomLabel();
}

/* --- State helpers ------------------------------------------------------ */

function commit(next: EditorState): void {
  history.push(state);
  state = next;
  syncButtons();
  render();
}

function undo(): void {
  const previous = history.undo(state);
  if (previous === null) {
    return;
  }
  state = previous;
  previewState = null;
  selectedId = null;
  syncButtons();
  render();
}

function redo(): void {
  const next = history.redo(state);
  if (next === null) {
    return;
  }
  state = next;
  previewState = null;
  selectedId = null;
  syncButtons();
  render();
}

function syncButtons(): void {
  undoButton.disabled = !history.canUndo;
  redoButton.disabled = !history.canRedo;
  document.querySelectorAll<HTMLButtonElement>("#action-group button").forEach((button) => {
    button.disabled = busy;
  });
}

function select(id: string | null): void {
  selectedId = id;
  render();
}

function deleteSelected(): void {
  if (selectedId === null || findShape(state, selectedId) === null) {
    selectedId = null;
    render();
    return;
  }
  commit(withoutShape(state, selectedId));
  selectedId = null;
  render();
}

/* --- Tool context ------------------------------------------------------- */

const toolContext: ToolContext = {
  state: () => state,
  style: () => ({ color, strokeWidth, redactMode }),
  selectedId: () => selectedId,
  select,
  commit,
  showDraft: (shape) => {
    draft = shape;
    render();
  },
  showPreview: (preview) => {
    previewState = preview;
    render();
  },
  cropPreview: (rect) => {
    cropPreview = rect;
    render();
  },
  applyCrop,
  beginText: openTextEditor,
  setCursor: (cursor) => {
    stage.style.cursor = cursor;
  },
};

const controller = new ToolController(toolContext);

/* --- Crop --------------------------------------------------------------- */

function applyCrop(rect: Rect): void {
  const clipped = intersectRect(rect, { x: 0, y: 0, width: baseWidth, height: baseHeight });
  if (clipped === null) {
    return;
  }
  const cropped = document.createElement("canvas");
  cropped.width = Math.max(1, Math.round(clipped.width));
  cropped.height = Math.max(1, Math.round(clipped.height));
  const croppedContext = cropped.getContext("2d");
  if (croppedContext === null) {
    toast("No se pudo recortar", true);
    return;
  }
  croppedContext.drawImage(
    baseCanvas,
    clipped.x,
    clipped.y,
    clipped.width,
    clipped.height,
    0,
    0,
    cropped.width,
    cropped.height,
  );

  baseCanvas = cropped;
  baseWidth = cropped.width;
  baseHeight = cropped.height;
  state = {
    shapes: state.shapes.map((shape) => translateShape(shape, { x: -clipped.x, y: -clipped.y })),
    nextStep: state.nextStep,
  };
  // Cropping rewrites the base image, so the previous snapshots no longer match it.
  history.reset();
  selectedId = null;
  cropPreview = null;
  statusSize.textContent = `${baseWidth} × ${baseHeight}`;
  fitView();
  syncButtons();
  setTool("select");
  toast("Imagen recortada");
}

/* --- Inline text -------------------------------------------------------- */

function openTextEditor(point: Point): void {
  const shape = createTextShape(point, { color, strokeWidth });
  pendingText = shape;
  const fontSize = Math.max(12, shape.fontSize * view.scale);
  textInput.hidden = false;
  textInput.value = "";
  textInput.style.left = `${point.x * view.scale + view.offsetX}px`;
  textInput.style.top = `${point.y * view.scale + view.offsetY - fontSize}px`;
  textInput.style.fontSize = `${fontSize}px`;
  textInput.style.lineHeight = "1.25";
  textInput.focus();
}

function commitText(): void {
  if (pendingText === null) {
    return;
  }
  const shape = pendingText;
  pendingText = null;
  textInput.hidden = true;
  const text = textInput.value.trim();
  if (text.length === 0) {
    render();
    return;
  }
  commit(withShape(state, { ...shape, text }));
}

function cancelText(): void {
  pendingText = null;
  textInput.hidden = true;
  textInput.value = "";
  render();
}

/* --- Stickers ----------------------------------------------------------- */

/** Box for a freshly inserted sticker, centred in the image. */
function stickerRect(): Rect {
  const height = Math.max(STICKER_MIN_HEIGHT, Math.round(baseHeight * STICKER_HEIGHT_RATIO));
  const width = Math.max(height, Math.round(baseWidth * STICKER_WIDTH_RATIO));
  return {
    x: Math.round((baseWidth - width) / 2),
    y: Math.round((baseHeight - height) / 2),
    width,
    height,
  };
}

/** Adds the sticker and leaves it selected so it can be moved or resized at once. */
function insertSticker(glyph: string, src: string | null): void {
  const shape = createStickerShape(stickerRect(), glyph, src, { color, strokeWidth });
  commit(withShape(state, shape));
  selectedId = shape.id;
  setTool("select");
  render();
  toast(src === null ? "Emoji insertado" : "Imagen insertada");
}

function closeStickerPopover(): void {
  stickerPopover.hidden = true;
  stickerButton.setAttribute("aria-expanded", "false");
}

function toggleStickerPopover(): void {
  if (!stickerPopover.hidden) {
    closeStickerPopover();
    return;
  }
  closeCensorPopover();
  const bounds = stickerButton.getBoundingClientRect();
  stickerPopover.hidden = false;
  stickerPopover.style.left = `${Math.max(8, Math.round(bounds.left))}px`;
  stickerPopover.style.top = `${Math.round(bounds.bottom + 6)}px`;
  stickerButton.setAttribute("aria-expanded", "true");
}

function closeCensorPopover(): void {
  censorPopover.hidden = true;
  censorButton.setAttribute("aria-expanded", "false");
}

function toggleCensorPopover(): void {
  if (!censorPopover.hidden) {
    closeCensorPopover();
    return;
  }
  closeStickerPopover();
  const bounds = censorButton.getBoundingClientRect();
  censorPopover.hidden = false;
  censorPopover.style.left = `${Math.max(8, Math.round(bounds.left))}px`;
  censorPopover.style.top = `${Math.round(bounds.bottom + 6)}px`;
  censorButton.setAttribute("aria-expanded", "true");
}

/** Keeps the button title and the menu options in sync with the chosen effect. */
function syncCensorMenu(): void {
  const title = `Censurar: ${redactModeLabel(redactMode)}`;
  censorButton.title = title;
  censorButton.setAttribute("aria-label", title);
  censorPopover.querySelectorAll<HTMLButtonElement>("[data-censor]").forEach((button) => {
    button.classList.toggle("is-active", button.dataset["censor"] === redactMode);
  });
}

/** Applies the effect picked in the menu and arms the censor tool. */
function applyRedactMode(next: RedactMode): void {
  redactMode = next;
  syncCensorMenu();
  closeCensorPopover();
  setTool("redact");
}

/** Native picker → asset URL → decoded image, so the export can paint it synchronously. */
async function pickStickerImage(): Promise<void> {
  const picked = await open({
    title: "Elegir imagen",
    multiple: false,
    directory: false,
    filters: [{ name: "Imágenes", extensions: ["png", "jpg", "jpeg", "webp", "gif"] }],
  });
  const path = Array.isArray(picked) ? picked[0] : picked;
  if (path === undefined || path === null) {
    return;
  }
  const src = convertFileSrc(path);
  await preloadSticker(src);
  closeStickerPopover();
  insertSticker("", src);
}

/* --- Export ------------------------------------------------------------- */

async function flatten(): Promise<Uint8Array> {
  const canvas = renderFlattened(baseCanvas, baseWidth, baseHeight, state.shapes);
  const blob = await new Promise<Blob | null>((resolve) => {
    canvas.toBlob((value) => resolve(value), "image/png");
  });
  if (blob === null) {
    throw new Error("No se pudo exportar la imagen a PNG");
  }
  return new Uint8Array(await blob.arrayBuffer());
}

async function withBusy(task: () => Promise<void>): Promise<void> {
  if (busy) {
    return;
  }
  busy = true;
  syncButtons();
  try {
    await task();
  } catch (error) {
    logError("acción", error);
    toast("No se pudo completar la acción", true);
  } finally {
    busy = false;
    syncButtons();
  }
}

function saveMessage(mode: SaveMode, path: string | null): string {
  switch (mode) {
    case "copy":
      return "Copiado al portapapeles";
    case "replace":
      return `Reemplazado: ${fileName(path)}`;
    case "save":
    case "saveAs":
      return `Guardado: ${fileName(path)}`;
  }
}

function fileName(path: string | null): string {
  if (path === null) {
    return "la imagen";
  }
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] ?? path;
}

async function runSave(mode: SaveMode): Promise<void> {
  await withBusy(async () => {
    const png = await flatten();
    let target: string | null = null;
    if (mode === "saveAs") {
      target = await save({
        title: "Guardar imagen editada",
        defaultPath: `Captura_${captureId}.png`,
        filters: [{ name: "PNG", extensions: ["png"] }],
      });
      if (target === null) {
        return;
      }
    }
    const record = await saveEdited(captureId, png, mode, target);
    toast(saveMessage(mode, record.path));
  });
}

async function runPinAction(): Promise<void> {
  await withBusy(async () => {
    const png = await flatten();
    const id = await registerEdited(png);
    await openPin(id);
    toast("Imagen fijada en pantalla");
  });
}

async function runOcrAction(): Promise<void> {
  await withBusy(async () => {
    const png = await flatten();
    const id = await registerEdited(png);
    const summary = await runOcr(id);
    toast(
      summary.characters > 0 ? `Texto copiado (${summary.lines} líneas)` : "No se encontró texto",
      summary.characters === 0,
    );
  });
}

/* --- Toast -------------------------------------------------------------- */

let toastTimer = 0;

function toast(message: string, isError = false): void {
  window.clearTimeout(toastTimer);
  toastNode.textContent = message;
  toastNode.hidden = false;
  toastNode.classList.toggle("is-error", isError);
  toastTimer = window.setTimeout(() => {
    toastNode.hidden = true;
  }, 2600);
}

/* --- Pointer input ------------------------------------------------------ */

let panning: { pointerId: number; startX: number; startY: number; originX: number; originY: number } | null =
  null;

function toImage(event: PointerEvent): Point {
  const rect = stage.getBoundingClientRect();
  return {
    x: (event.clientX - rect.left - view.offsetX) / view.scale,
    y: (event.clientY - rect.top - view.offsetY) / view.scale,
  };
}

function toCanvas(event: PointerEvent | WheelEvent): Point {
  const rect = stage.getBoundingClientRect();
  return { x: event.clientX - rect.left, y: event.clientY - rect.top };
}

function onPointerDown(event: PointerEvent): void {
  if (busy || !textInput.hidden) {
    return;
  }
  if (event.button === 1) {
    event.preventDefault();
    panning = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      originX: view.offsetX,
      originY: view.offsetY,
    };
    stage.setPointerCapture(event.pointerId);
    return;
  }
  if (event.button !== 0) {
    return;
  }
  stage.setPointerCapture(event.pointerId);
  controller.pointerDown(tool, toImage(event));
}

function onPointerMove(event: PointerEvent): void {
  if (panning !== null && panning.pointerId === event.pointerId) {
    view = {
      scale: view.scale,
      offsetX: panning.originX + (event.clientX - panning.startX),
      offsetY: panning.originY + (event.clientY - panning.startY),
    };
    render();
    return;
  }
  if (controller.active) {
    controller.pointerMove(toImage(event));
    return;
  }
  if (tool === "select") {
    controller.hover(toImage(event));
  }
}

function onPointerUp(event: PointerEvent): void {
  if (panning !== null) {
    panning = null;
    return;
  }
  if (!controller.active) {
    return;
  }
  controller.pointerUp(toImage(event));
}

function onWheel(event: WheelEvent): void {
  if (!event.ctrlKey) {
    return;
  }
  event.preventDefault();
  const factor = event.deltaY < 0 ? ZOOM_STEP : 1 / ZOOM_STEP;
  setZoom(view.scale * factor, toCanvas(event));
}

/* --- Toolbar ------------------------------------------------------------ */

function setTool(next: ToolName): void {
  controller.cancel();
  tool = next;
  document.querySelectorAll<HTMLButtonElement>("[data-tool]").forEach((button) => {
    button.classList.toggle("is-active", button.dataset["tool"] === next);
  });
  statusHint.textContent =
    next === "redact" ? `Arrastra para censurar (${redactModeLabel(redactMode)})` : HINTS[next];
  stage.style.cursor = next === "select" ? "default" : "crosshair";
}

function setColor(next: string): void {
  color = next;
  document.querySelectorAll<HTMLButtonElement>("[data-color]").forEach((button) => {
    button.classList.toggle("is-active", button.dataset["color"]?.toLowerCase() === next.toLowerCase());
  });
}

function setWidth(next: number): void {
  strokeWidth = next;
  document.querySelectorAll<HTMLButtonElement>("[data-width]").forEach((button) => {
    button.classList.toggle("is-active", Number(button.dataset["width"]) === next);
  });
}

function wire(): void {
  document.querySelectorAll<HTMLButtonElement>("[data-tool]").forEach((button) => {
    button.addEventListener("click", () => {
      const value = button.dataset["tool"];
      if (value === undefined) {
        return;
      }
      // Censor has three effects, so the button opens its menu instead of arming directly.
      if (value === "redact") {
        toggleCensorPopover();
        return;
      }
      setTool(value as ToolName);
    });
  });

  censorPopover.querySelectorAll<HTMLButtonElement>("[data-censor]").forEach((button) => {
    button.addEventListener("click", () => {
      const value = button.dataset["censor"];
      if (value !== undefined && isRedactMode(value)) {
        applyRedactMode(value);
      }
    });
  });

  document.addEventListener("pointerdown", (event) => {
    if (censorPopover.hidden) {
      return;
    }
    const target = event.target;
    if (!(target instanceof Node) || censorPopover.contains(target) || censorButton.contains(target)) {
      return;
    }
    closeCensorPopover();
  });

  document.querySelectorAll<HTMLButtonElement>("[data-color]").forEach((button) => {
    button.addEventListener("click", () => {
      const value = button.dataset["color"];
      if (value !== undefined) {
        setColor(value);
      }
    });
  });

  byId<HTMLInputElement>("custom-color").addEventListener("input", (event) => {
    const target = event.target;
    if (target instanceof HTMLInputElement) {
      setColor(target.value.toUpperCase());
    }
  });

  stickerButton.addEventListener("click", (event) => {
    event.stopPropagation();
    toggleStickerPopover();
  });

  document.querySelectorAll<HTMLButtonElement>("[data-emoji]").forEach((button) => {
    button.addEventListener("click", () => {
      const glyph = button.dataset["emoji"];
      if (glyph === undefined) {
        return;
      }
      closeStickerPopover();
      insertSticker(glyph, null);
    });
  });

  byId<HTMLButtonElement>("sticker-file").addEventListener("click", () => {
    void pickStickerImage().catch((error: unknown) => {
      logError("sticker", error);
      toast("No se pudo cargar la imagen", true);
    });
  });

  document.addEventListener("pointerdown", (event) => {
    if (stickerPopover.hidden) {
      return;
    }
    const target = event.target;
    if (!(target instanceof Node) || stickerPopover.contains(target) || stickerButton.contains(target)) {
      return;
    }
    closeStickerPopover();
  });

  document.querySelectorAll<HTMLButtonElement>("[data-width]").forEach((button) => {
    button.addEventListener("click", () => {
      const value = Number(button.dataset["width"]);
      if (Number.isFinite(value)) {
        setWidth(value);
      }
    });
  });

  byId<HTMLButtonElement>("btn-undo").addEventListener("click", undo);
  byId<HTMLButtonElement>("btn-redo").addEventListener("click", redo);
  byId<HTMLButtonElement>("btn-fit").addEventListener("click", fitView);
  byId<HTMLButtonElement>("btn-copy").addEventListener("click", () => void runSave("copy"));
  byId<HTMLButtonElement>("btn-save").addEventListener("click", () => void runSave("save"));
  replaceButton.addEventListener("click", () => void runSave("replace"));
  byId<HTMLButtonElement>("btn-save-as").addEventListener("click", () => void runSave("saveAs"));
  byId<HTMLButtonElement>("btn-pin").addEventListener("click", () => void runPinAction());
  byId<HTMLButtonElement>("btn-ocr").addEventListener("click", () => void runOcrAction());

  stage.addEventListener("pointerdown", onPointerDown);
  stage.addEventListener("pointermove", onPointerMove);
  stage.addEventListener("pointerup", onPointerUp);
  stage.addEventListener("pointercancel", onPointerUp);
  stage.addEventListener("wheel", onWheel, { passive: false });
  stage.addEventListener("dblclick", () => {
    if (tool === "select") {
      selectedId = null;
      render();
    }
  });

  textInput.addEventListener("blur", commitText);
  textInput.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      event.preventDefault();
      cancelText();
    } else if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      commitText();
    }
  });

  document.addEventListener("keydown", onKeyDown);
  window.addEventListener("resize", () => {
    resizeCanvas();
    fitView();
  });
}

function onKeyDown(event: KeyboardEvent): void {
  const ctrl = event.ctrlKey || event.metaKey;
  if (!textInput.hidden) {
    return;
  }
  const key = event.key.toLowerCase();

  if (ctrl && key === "z") {
    event.preventDefault();
    if (event.shiftKey) {
      redo();
    } else {
      undo();
    }
    return;
  }
  if (ctrl && key === "y") {
    event.preventDefault();
    redo();
    return;
  }
  if (ctrl && key === "c") {
    event.preventDefault();
    void runSave("copy");
    return;
  }
  if (ctrl && key === "s") {
    event.preventDefault();
    void runSave("save");
    return;
  }
  if (event.key === "Delete" || event.key === "Backspace") {
    event.preventDefault();
    deleteSelected();
    return;
  }
  if (event.key === "Escape") {
    event.preventDefault();
    if (!censorPopover.hidden) {
      closeCensorPopover();
      return;
    }
    controller.cancel();
    selectedId = null;
    draft = null;
    previewState = null;
    render();
  }
}

/* --- Boot --------------------------------------------------------------- */

async function loadCapture(): Promise<void> {
  const bytes = await getCapturePng(captureId);
  const blob = new Blob([bytes], { type: "image/png" });
  const bitmap = await createImageBitmap(blob);

  baseCanvas = document.createElement("canvas");
  baseCanvas.width = bitmap.width;
  baseCanvas.height = bitmap.height;
  baseWidth = bitmap.width;
  baseHeight = bitmap.height;
  const baseContext = baseCanvas.getContext("2d");
  if (baseContext === null) {
    throw new Error("No se pudo preparar la imagen base");
  }
  baseContext.drawImage(bitmap, 0, 0);
  bitmap.close();

  statusSize.textContent = `${baseWidth} × ${baseHeight}`;
}

/** Offers "Reemplazar original" only when the capture already exists on disk. */
async function applySaveMode(): Promise<void> {
  let originalPath: string | null = null;
  try {
    originalPath = await getCapturePath(captureId);
  } catch (error) {
    logError("ruta de la captura", error);
  }
  if (originalPath === null) {
    return;
  }
  replaceButton.hidden = false;
  saveLabel.textContent = "Guardar copia";
  replaceButton.title = `Reemplazar ${fileName(originalPath)}`;
}

async function init(): Promise<void> {
  mountIcons();

  const label = getCurrentWindow().label;
  const parsed = Number.parseInt(label.replace("editor-", ""), 10);
  if (Number.isNaN(parsed) || parsed <= 0) {
    throw new Error(`La ventana ${label} no identifica ninguna captura`);
  }
  captureId = parsed;

  await loadCapture();
  await applySaveMode();
  resizeCanvas();
  fitView();
  wire();
  syncCensorMenu();
  setTool("select");
  setColor(color);
  setWidth(strokeWidth);
  syncButtons();
}

void init().catch((error: unknown) => {
  logError("inicializar", error);
  toast("No se pudo abrir la imagen", true);
});
