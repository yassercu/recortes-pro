/**
 * Freeze-frame selection overlay: region mode (drag/resize + magnifier) and
 * window mode (hover highlight + click). One window per monitor.
 */
import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import {
  cancelRecordSelection,
  cancelRegion,
  copyText,
  finishRecordFullscreen,
  finishRecordRegion,
  finishRecordWindow,
  finishRegion,
  finishRegionEdited,
  finishWindow,
  getOverlayFrame,
  getOverlayInfo,
  getSettings,
  overlayReady,
  type AudioMode,
  type CaptureIntent,
  type CaptureMode,
  type PostAction,
  type Rect,
  type WindowInfo,
} from "./lib/api";
import { mountIcons } from "./lib/icons";
import {
  createStickerShape,
  shapeBounds,
  type RedactMode,
  type Shape,
  type ToolName,
} from "./editor/model";
import { drawShape, preloadSticker, type Scene } from "./editor/render";
import { ToolController, type ToolContext, type ToolStyle } from "./editor/tools";
import { isQuickTool, isRedactMode, redactModeLabel, stickerRect } from "./overlay-edit";

const ACCENT = "#C9F458";
const DIM = "rgba(8, 14, 11, 0.55)";
const WINDOW_TINT = "rgba(201, 244, 88, 0.16)";
const HANDLE = 9;
const MIN_SELECTION = 4;
const ZOOM = 8;
const MAG_SIZE = 120;
const MAG_SPAN = MAG_SIZE / ZOOM;
const MAG_GAP = 20;
/** Style of the quick shapes drawn in the overlay; the censor effect is user-selected. */
const QUICK_STYLE: ToolStyle = { color: ACCENT, strokeWidth: 3, redactMode: "solid" };

type Handle = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";

const HANDLES: readonly Handle[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];

interface Point {
  x: number;
  y: number;
}

interface Selection {
  x: number;
  y: number;
  width: number;
  height: number;
}

interface Drag {
  kind: "new" | "move" | "resize";
  handle: Handle | null;
  start: Point;
  origin: Selection;
}

function byId<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (node === null) {
    throw new Error(`Elemento #${id} no encontrado en overlay.html`);
  }
  return node as T;
}

function logError(scope: string, error: unknown): void {
  console.error(`[overlay] ${scope}`, error);
}

const canvas = byId<HTMLCanvasElement>("stage");
const magnifier = byId<HTMLCanvasElement>("magnifier");
const magnifierInfo = byId<HTMLDivElement>("magnifier-info");
const magnifierSwatch = byId<HTMLSpanElement>("magnifier-swatch");
const magnifierHex = byId<HTMLSpanElement>("magnifier-hex");
const magnifierCoords = byId<HTMLSpanElement>("magnifier-coords");
const sizeLabel = byId<HTMLDivElement>("size-label");
const windowChip = byId<HTMLDivElement>("window-chip");
const windowTitle = byId<HTMLSpanElement>("window-title");
const windowApp = byId<HTMLSpanElement>("window-app");
const mini = byId<HTMLDivElement>("mini");
const stickerPopover = byId<HTMLDivElement>("sticker-popover");
const stickerButton = byId<HTMLButtonElement>("btn-sticker");
const censorPopover = byId<HTMLDivElement>("censor-popover");
const censorButton = byId<HTMLButtonElement>("btn-censor");
const recMini = byId<HTMLDivElement>("rec-mini");
const recAudio = byId<HTMLSelectElement>("rec-audio");
const recFps = byId<HTMLSelectElement>("rec-fps");
const hint = byId<HTMLDivElement>("hint");

const context = canvas.getContext("2d");
if (context === null) {
  throw new Error("El overlay no puede crear un contexto 2D");
}
const ctx: CanvasRenderingContext2D = context;

const magnifierContext = magnifier.getContext("2d", { willReadFrequently: true });
if (magnifierContext === null) {
  throw new Error("La lupa no puede crear un contexto 2D");
}
const magCtx: CanvasRenderingContext2D = magnifierContext;

/** 1:1 bitmap of the frozen frame, used for colour sampling and the magnifier. */
const sourceCanvas = document.createElement("canvas");
const sourceContext = sourceCanvas.getContext("2d", { willReadFrequently: true });

let mode: CaptureMode = "region";
let monitor: Rect = { x: 0, y: 0, width: 1, height: 1 };
let frameWidth = 1;
let frameHeight = 1;
let cssWidth = 1;
let cssHeight = 1;
let scaleX = 1;
let scaleY = 1;
let monitorIndex = 0;
let windows: readonly WindowInfo[] = [];
let selection: Selection | null = null;
let drag: Drag | null = null;
let pointer: Point = { x: 0, y: 0 };
let hoveredWindow: WindowInfo | null = null;
/** Record mode: window clicked by the user, waiting for an explicit confirmation. */
let pickedWindow: WindowInfo | null = null;
let pickedPoint: Point | null = null;
let busy = false;
let recordAudio: AudioMode = "none";
let recordFps = 30;

/* --- Quick editing (shapes live in physical frame pixels) --------------- */
let shapes: Shape[] = [];
let editTool: ToolName | null = null;
let selectedId: string | null = null;
/** Source of the last inserted sticker (emoji `null`, image its asset URL). */
let stickerSrc: string | null = null;
/** Effect used by the «Censurar» quick tool, picked from its popover. */
let redactMode: RedactMode = "solid";
/** Snapshots taken before every committed change; the pop is the undo. */
let undoStack: Shape[][] = [];
/** Live shapes of a move/resize drag, cleared on pointer-up. */
let preview: Shape[] | null = null;
/** Shape being dragged out, not committed yet. */
let draft: Shape | null = null;

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

function pointInRect(point: Point, rect: Selection): boolean {
  return (
    point.x >= rect.x &&
    point.x <= rect.x + rect.width &&
    point.y >= rect.y &&
    point.y <= rect.y + rect.height
  );
}

function normalize(origin: Point, current: Point): Selection {
  const x = Math.min(origin.x, current.x);
  const y = Math.min(origin.y, current.y);
  return {
    x,
    y,
    width: Math.abs(current.x - origin.x),
    height: Math.abs(current.y - origin.y),
  };
}

function handleCentres(rect: Selection): { handle: Handle; point: Point }[] {
  const left = rect.x;
  const top = rect.y;
  const right = rect.x + rect.width;
  const bottom = rect.y + rect.height;
  const middleX = left + rect.width / 2;
  const middleY = top + rect.height / 2;
  return [
    { handle: "nw", point: { x: left, y: top } },
    { handle: "n", point: { x: middleX, y: top } },
    { handle: "ne", point: { x: right, y: top } },
    { handle: "e", point: { x: right, y: middleY } },
    { handle: "se", point: { x: right, y: bottom } },
    { handle: "s", point: { x: middleX, y: bottom } },
    { handle: "sw", point: { x: left, y: bottom } },
    { handle: "w", point: { x: left, y: middleY } },
  ];
}

function handleAt(point: Point): Handle | null {
  if (selection === null) {
    return null;
  }
  for (const { handle, point: centre } of handleCentres(selection)) {
    const box: Selection = {
      x: centre.x - HANDLE / 2,
      y: centre.y - HANDLE / 2,
      width: HANDLE,
      height: HANDLE,
    };
    if (pointInRect(point, box)) {
      return handle;
    }
  }
  return null;
}

function resizeSelection(origin: Selection, handle: Handle, current: Point): Selection {
  let left = origin.x;
  let top = origin.y;
  let right = origin.x + origin.width;
  let bottom = origin.y + origin.height;

  if (handle.includes("w")) {
    left = clamp(current.x, 0, right - MIN_SELECTION);
  }
  if (handle.includes("e")) {
    right = clamp(current.x, left + MIN_SELECTION, cssWidth);
  }
  if (handle.includes("n")) {
    top = clamp(current.y, 0, bottom - MIN_SELECTION);
  }
  if (handle.includes("s")) {
    bottom = clamp(current.y, top + MIN_SELECTION, cssHeight);
  }

  return { x: left, y: top, width: right - left, height: bottom - top };
}

function moveSelection(origin: Selection, delta: Point): Selection {
  const x = clamp(origin.x + delta.x, 0, cssWidth - origin.width);
  const y = clamp(origin.y + delta.y, 0, cssHeight - origin.height);
  return { x, y, width: origin.width, height: origin.height };
}

function cursorFor(handle: Handle | null): string {
  switch (handle) {
    case "nw":
    case "se":
      return "nwse-resize";
    case "ne":
    case "sw":
      return "nesw-resize";
    case "n":
    case "s":
      return "ns-resize";
    case "e":
    case "w":
      return "ew-resize";
    default:
      return "crosshair";
  }
}

/** Physical frame pixel for a CSS point. */
function toPhysicalX(cssX: number): number {
  return Math.floor(cssX * scaleX);
}

function toPhysicalY(cssY: number): number {
  return Math.floor(cssY * scaleY);
}

/** Physical pixel point for a CSS pointer position. */
function physicalPoint(point: Point): Point {
  return { x: toPhysicalX(point.x), y: toPhysicalY(point.y) };
}

/** Current selection in physical pixels, clamped to the frozen frame. */
function physicalSelection(): Rect | null {
  if (selection === null) {
    return null;
  }
  const x = clamp(toPhysicalX(selection.x), 0, Math.max(0, frameWidth - 1));
  const y = clamp(toPhysicalY(selection.y), 0, Math.max(0, frameHeight - 1));
  const width = clamp(Math.max(1, Math.round(selection.width * scaleX)), 1, Math.max(1, frameWidth - x));
  const height = clamp(Math.max(1, Math.round(selection.height * scaleY)), 1, Math.max(1, frameHeight - y));
  return { x, y, width, height };
}

function selectedShape(list: readonly Shape[]): Shape | null {
  if (selectedId === null) {
    return null;
  }
  return list.find((shape) => shape.id === selectedId) ?? null;
}

/**
 * Bridges the editor's tool state machine to the overlay: the editor works with
 * `EditorState`, the overlay keeps a plain array plus the undo snapshots.
 */
const toolContext: ToolContext = {
  state: () => ({ shapes, nextStep: 1 }),
  style: () => ({ ...QUICK_STYLE, redactMode }),
  selectedId: () => selectedId,
  select: (id) => {
    selectedId = id;
  },
  commit: (next) => {
    if (next.shapes !== shapes) {
      undoStack.push(shapes.slice());
    }
    shapes = next.shapes.slice();
    syncQuickButtons();
  },
  showDraft: (shape) => {
    draft = shape;
  },
  showPreview: (next) => {
    preview = next === null ? null : next.shapes.slice();
  },
  cropPreview: () => undefined,
  applyCrop: () => undefined,
  beginText: () => undefined,
  setCursor: (cursor) => {
    canvas.style.cursor = cursor;
  },
};

const toolbox = new ToolController(toolContext);

function setEditTool(next: ToolName | null): void {
  editTool = editTool === next ? null : next;
  toolbox.cancel();
  draft = null;
  preview = null;
  if (editTool !== "select") {
    selectedId = null;
  }
  closeStickerPopover();
  closeCensorPopover();
  canvas.style.cursor = editTool === null ? "crosshair" : editTool === "select" ? "default" : "crosshair";
  syncQuickButtons();
  draw();
}

/** Esc: drops the tool, the in-flight shape and the selection of a shape. */
function clearEditing(): void {
  toolbox.cancel();
  editTool = null;
  selectedId = null;
  draft = null;
  preview = null;
  closeStickerPopover();
  closeCensorPopover();
  canvas.style.cursor = "crosshair";
  syncQuickButtons();
  draw();
}

function undoEdit(): void {
  const snapshot = undoStack.pop();
  if (snapshot === undefined) {
    return;
  }
  shapes = snapshot;
  selectedId = null;
  preview = null;
  draft = null;
  syncQuickButtons();
  draw();
}

/** «Recortar»: back to picking a region; the shapes stay for the next selection. */
function recrop(): void {
  toolbox.cancel();
  editTool = null;
  selectedId = null;
  draft = null;
  preview = null;
  selection = null;
  closeStickerPopover();
  closeCensorPopover();
  syncQuickButtons();
  draw();
  updateChrome();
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
  const bounds = stickerButton.getBoundingClientRect();
  stickerPopover.hidden = false;
  const width = stickerPopover.offsetWidth;
  const height = stickerPopover.offsetHeight;
  stickerPopover.style.left = `${clamp(Math.round(bounds.left), 4, Math.max(4, cssWidth - width - 4))}px`;
  stickerPopover.style.top = `${clamp(Math.round(bounds.bottom + 6), 4, Math.max(4, cssHeight - height - 4))}px`;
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
  const width = censorPopover.offsetWidth;
  const height = censorPopover.offsetHeight;
  // The mini bar can sit close to the bottom edge, so the menu opens upwards when needed.
  const below = bounds.bottom + 6;
  const top = below + height <= cssHeight - 4 ? below : Math.max(4, bounds.top - height - 6);
  censorPopover.style.left = `${clamp(Math.round(bounds.left), 4, Math.max(4, cssWidth - width - 4))}px`;
  censorPopover.style.top = `${top}px`;
  censorButton.setAttribute("aria-expanded", "true");
}

/** Keeps the «Censurar» button and the menu options in sync with the chosen effect. */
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
  if (editTool !== "redact") {
    setEditTool("redact");
  }
}

/** Inserts the sticker centred in the selection and leaves it ready to move. */
function insertSticker(glyph: string, src: string | null): void {
  if (selection === null) {
    return;
  }
  const physical = physicalSelection();
  if (physical === null) {
    return;
  }
  stickerSrc = src;
  const shape = createStickerShape(stickerRect(physical), glyph, stickerSrc, QUICK_STYLE);
  undoStack.push(shapes.slice());
  shapes = [...shapes, shape];
  selectedId = shape.id;
  editTool = "select";
  closeStickerPopover();
  syncQuickButtons();
  draw();
}

/** Native picker → asset URL → decoded image, so the flatten can paint it at once. */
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
  insertSticker("", src);
}

function syncQuickButtons(): void {
  const enabled = mode === "region" && !busy;
  mini.querySelectorAll<HTMLButtonElement>("[data-quick]").forEach((button) => {
    button.disabled = !enabled;
    const active = button.dataset["quick"] === editTool;
    button.classList.toggle("is-active", active);
    if (button.dataset["quick"] !== "sticker") {
      button.setAttribute("aria-pressed", String(active));
    }
  });
  const recropButton = mini.querySelector<HTMLButtonElement>('[data-action="recrop"]');
  if (recropButton !== null) {
    recropButton.disabled = !enabled;
  }
  const undoButton = mini.querySelector<HTMLButtonElement>('[data-action="undo"]');
  if (undoButton !== null) {
    undoButton.disabled = !enabled || undoStack.length === 0;
  }
}

/** Draws the committed shapes, the draft and the selected box, clipped to the selection. */
function drawShapes(): void {
  if (selection === null) {
    return;
  }
  const visible = preview ?? shapes;
  ctx.save();
  ctx.beginPath();
  ctx.rect(selection.x, selection.y, selection.width, selection.height);
  ctx.clip();
  // CSS → physical: the shapes are stored in frame pixels, the canvas paints CSS ones.
  ctx.scale(1 / scaleX, 1 / scaleY);
  const scene: Scene = {
    base: sourceCanvas,
    baseWidth: frameWidth,
    baseHeight: frameHeight,
    shapes: visible,
    view: { scale: 1 / scaleX, offsetX: 0, offsetY: 0 },
    selectedId,
    draft,
    crop: null,
  };
  for (const shape of visible) {
    drawShape(ctx, shape, scene);
  }
  if (draft !== null) {
    drawShape(ctx, draft, scene);
  }
  ctx.restore();

  const selected = selectedShape(visible);
  if (selected === null) {
    return;
  }
  const bounds = shapeBounds(selected);
  ctx.save();
  ctx.strokeStyle = ACCENT;
  ctx.lineWidth = 1;
  ctx.setLineDash([4, 3]);
  ctx.strokeRect(
    bounds.x / scaleX - 1,
    bounds.y / scaleY - 1,
    bounds.width / scaleX + 2,
    bounds.height / scaleY + 2,
  );
  ctx.restore();
}

/**
 * Flattens the selection into a PNG at native resolution: the frozen frame cropped at the
 * physical selection plus every shape painted in physical coordinates.
 */
async function flattenSelection(physical: Rect): Promise<Uint8Array> {
  const output = document.createElement("canvas");
  output.width = Math.max(1, physical.width);
  output.height = Math.max(1, physical.height);
  const outputContext = output.getContext("2d");
  if (outputContext === null) {
    throw new Error("No se pudo crear el lienzo de la selección");
  }
  outputContext.drawImage(
    sourceCanvas,
    physical.x,
    physical.y,
    output.width,
    output.height,
    0,
    0,
    output.width,
    output.height,
  );
  outputContext.save();
  outputContext.beginPath();
  outputContext.rect(0, 0, output.width, output.height);
  outputContext.clip();
  outputContext.translate(-physical.x, -physical.y);
  const scene: Scene = {
    base: sourceCanvas,
    baseWidth: frameWidth,
    baseHeight: frameHeight,
    shapes,
    view: { scale: 1, offsetX: 0, offsetY: 0 },
    selectedId: null,
    draft: null,
    crop: null,
  };
  for (const shape of shapes) {
    drawShape(outputContext, shape, scene);
  }
  outputContext.restore();

  const blob = await new Promise<Blob | null>((resolve) => {
    output.toBlob((value) => resolve(value), "image/png");
  });
  if (blob === null) {
    throw new Error("No se pudo exportar la selección a PNG");
  }
  return new Uint8Array(await blob.arrayBuffer());
}

/** Absolute (virtual-desktop) physical rect of a window, for hit-testing. */
function windowAt(point: Point): WindowInfo | null {
  const absoluteX = monitor.x + toPhysicalX(point.x);
  const absoluteY = monitor.y + toPhysicalY(point.y);
  for (const candidate of windows) {
    const rect = candidate.rect;
    if (
      absoluteX >= rect.x &&
      absoluteX < rect.x + rect.width &&
      absoluteY >= rect.y &&
      absoluteY < rect.y + rect.height
    ) {
      return candidate;
    }
  }
  return null;
}

function windowToCss(rect: Rect): Selection {
  return {
    x: (rect.x - monitor.x) / scaleX,
    y: (rect.y - monitor.y) / scaleY,
    width: rect.width / scaleX,
    height: rect.height / scaleY,
  };
}

function drawFrame(): void {
  ctx.clearRect(0, 0, cssWidth, cssHeight);
  if (sourceContext !== null) {
    ctx.drawImage(sourceCanvas, 0, 0, cssWidth, cssHeight);
  }
  ctx.fillStyle = DIM;
  ctx.fillRect(0, 0, cssWidth, cssHeight);
}

function drawWindowHighlights(): void {
  for (const candidate of windows) {
    const rect = windowToCss(candidate.rect);
    const left = Math.max(0, rect.x);
    const top = Math.max(0, rect.y);
    const right = Math.min(cssWidth, rect.x + rect.width);
    const bottom = Math.min(cssHeight, rect.y + rect.height);
    if (right <= left || bottom <= top) {
      continue;
    }
    const hovered = candidate.id === hoveredWindow?.id;
    if (hovered) {
      ctx.fillStyle = WINDOW_TINT;
      ctx.fillRect(left, top, right - left, bottom - top);
      ctx.strokeStyle = ACCENT;
      ctx.lineWidth = 2;
    } else {
      ctx.strokeStyle = "rgba(255, 255, 255, 0.16)";
      ctx.lineWidth = 1;
    }
    ctx.strokeRect(left + 0.5, top + 0.5, right - left - 1, bottom - top - 1);
  }
}

function drawSelection(): void {
  if (selection === null) {
    return;
  }
  const { x, y, width, height } = selection;

  // Undim the selected area by redrawing the frame through a clip.
  ctx.save();
  ctx.beginPath();
  ctx.rect(x, y, width, height);
  ctx.clip();
  if (sourceContext !== null) {
    ctx.drawImage(sourceCanvas, 0, 0, cssWidth, cssHeight);
  }
  ctx.restore();

  // Quick edits are painted under the selection border so the handles stay visible.
  drawShapes();

  ctx.strokeStyle = ACCENT;
  ctx.lineWidth = 1.5;
  ctx.strokeRect(x + 0.5, y + 0.5, width - 1, height - 1);

  for (const handle of HANDLES) {
    const centre = handleCentres(selection).find((item) => item.handle === handle)?.point;
    if (centre === undefined) {
      continue;
    }
    ctx.fillStyle = ACCENT;
    ctx.fillRect(centre.x - HANDLE / 2, centre.y - HANDLE / 2, HANDLE, HANDLE);
    ctx.strokeStyle = "rgba(20, 32, 27, 0.9)";
    ctx.lineWidth = 1;
    ctx.strokeRect(centre.x - HANDLE / 2 + 0.5, centre.y - HANDLE / 2 + 0.5, HANDLE - 1, HANDLE - 1);
  }
}

function draw(): void {
  drawFrame();
  if (mode === "window" || (mode === "record" && drag === null)) {
    drawWindowHighlights();
  }
  drawSelection();
}

function positionSizeLabel(): void {
  if (selection === null) {
    sizeLabel.style.display = "none";
    return;
  }
  const physicalWidth = Math.round(selection.width * scaleX);
  const physicalHeight = Math.round(selection.height * scaleY);
  sizeLabel.textContent = `${physicalWidth} × ${physicalHeight}`;
  sizeLabel.style.display = "block";

  const labelWidth = sizeLabel.offsetWidth;
  const above = selection.y - 26;
  const left = clamp(selection.x, 4, Math.max(4, cssWidth - labelWidth - 4));
  sizeLabel.style.left = `${left}px`;
  sizeLabel.style.top = `${above >= 4 ? above : selection.y + 6}px`;
}

function placeMini(element: HTMLElement): void {
  const width = element.offsetWidth;
  const height = element.offsetHeight;
  const gap = 8;

  if (selection === null) {
    // Record mode keeps its toolbar reachable before a selection exists.
    element.style.left = `${Math.max(4, (cssWidth - width) / 2)}px`;
    element.style.top = `${Math.max(4, cssHeight - height - 56)}px`;
    return;
  }

  let top = selection.y + selection.height + gap;
  if (top + height > cssHeight - 4) {
    top = selection.y - height - gap;
  }
  if (top < 4) {
    top = clamp(selection.y + selection.height - height - gap, 4, Math.max(4, cssHeight - height - 4));
  }
  const left = clamp(selection.x, 4, Math.max(4, cssWidth - width - 4));
  element.style.left = `${left}px`;
  element.style.top = `${top}px`;
}

function positionMiniToolbar(): void {
  const recording = mode === "record";
  if (selection === null) {
    closeStickerPopover();
    closeCensorPopover();
  }
  mini.classList.toggle("is-visible", !recording && selection !== null);
  recMini.classList.toggle("is-visible", recording);
  if (recording) {
    placeMini(recMini);
  } else if (selection !== null) {
    placeMini(mini);
  }
}

function renderHint(): void {
  if (mode === "window") {
    hint.textContent = "Haz clic en una ventana para capturarla · Esc cancela";
    return;
  }
  if (mode === "record") {
    if (selection !== null) {
      hint.textContent =
        "Pulsa Grabar para empezar · F graba el monitor completo · Esc cancela";
    } else if (pickedWindow !== null) {
      hint.textContent =
        "Pulsa Grabar o Enter para grabar esta ventana · Esc cancela";
    } else {
      hint.textContent =
        "Arrastra para grabar una región, elige una ventana o pulsa F para el monitor completo · Esc cancela";
    }
    return;
  }
  hint.textContent =
    selection === null
      ? "Arrastra para seleccionar · Esc cancela"
      : "Enter confirma · ↑ ↓ ← → ajusta 1 px (Shift = 10) · C copia el color · Esc cancela";
}

function updateChrome(): void {
  positionSizeLabel();
  positionMiniToolbar();
  renderHint();
}

function placeMagnifier(): void {
  if (mode === "window") {
    magnifier.hidden = true;
    magnifierInfo.style.display = "none";
    return;
  }
  magnifier.hidden = false;
  magnifierInfo.style.display = "flex";

  const flipX = pointer.x + MAG_GAP + MAG_SIZE > cssWidth;
  const flipY = pointer.y + MAG_GAP + MAG_SIZE + 24 > cssHeight;
  const left = flipX ? pointer.x - MAG_GAP - MAG_SIZE : pointer.x + MAG_GAP;
  const top = flipY ? pointer.y - MAG_GAP - MAG_SIZE : pointer.y + MAG_GAP;
  magnifier.style.left = `${clamp(left, 2, Math.max(2, cssWidth - MAG_SIZE - 2))}px`;
  magnifier.style.top = `${clamp(top, 2, Math.max(2, cssHeight - MAG_SIZE - 2))}px`;

  const infoWidth = magnifierInfo.offsetWidth;
  const infoLeft = flipX ? pointer.x - MAG_GAP - infoWidth : pointer.x + MAG_GAP;
  const infoTop = flipY ? top - 26 : top + MAG_SIZE + 4;
  magnifierInfo.style.left = `${clamp(infoLeft, 2, Math.max(2, cssWidth - infoWidth - 2))}px`;
  magnifierInfo.style.top = `${clamp(infoTop, 2, Math.max(2, cssHeight - 24))}px`;
}

function updateMagnifier(): void {
  if (sourceContext === null) {
    return;
  }
  const physicalX = clamp(toPhysicalX(pointer.x), 0, frameWidth - 1);
  const physicalY = clamp(toPhysicalY(pointer.y), 0, frameHeight - 1);
  const span = Math.min(MAG_SPAN, frameWidth, frameHeight);
  const sourceX = clamp(physicalX - Math.floor(span / 2), 0, frameWidth - span);
  const sourceY = clamp(physicalY - Math.floor(span / 2), 0, frameHeight - span);

  magCtx.imageSmoothingEnabled = false;
  magCtx.clearRect(0, 0, MAG_SIZE, MAG_SIZE);
  magCtx.drawImage(sourceCanvas, sourceX, sourceY, span, span, 0, 0, MAG_SIZE, MAG_SIZE);

  // Pixel grid + crosshair aligned to the real pixel boundaries.
  magCtx.strokeStyle = "rgba(0, 0, 0, 0.28)";
  magCtx.lineWidth = 1;
  for (let index = 0; index <= span; index += 1) {
    const offset = index * ZOOM + 0.5;
    magCtx.beginPath();
    magCtx.moveTo(offset, 0);
    magCtx.lineTo(offset, MAG_SIZE);
    magCtx.stroke();
    magCtx.beginPath();
    magCtx.moveTo(0, offset);
    magCtx.lineTo(MAG_SIZE, offset);
    magCtx.stroke();
  }

  const crossX = (physicalX - sourceX + 0.5) * ZOOM;
  const crossY = (physicalY - sourceY + 0.5) * ZOOM;
  magCtx.strokeStyle = ACCENT;
  magCtx.lineWidth = 1;
  magCtx.beginPath();
  magCtx.moveTo(crossX, 0);
  magCtx.lineTo(crossX, MAG_SIZE);
  magCtx.moveTo(0, crossY);
  magCtx.lineTo(MAG_SIZE, crossY);
  magCtx.stroke();

  const pixel = sourceContext.getImageData(physicalX, physicalY, 1, 1).data;
  const hex = `#${[pixel[0] ?? 0, pixel[1] ?? 0, pixel[2] ?? 0]
    .map((channel) => channel.toString(16).padStart(2, "0"))
    .join("")
    .toUpperCase()}`;
  magnifierHex.textContent = hex;
  magnifierSwatch.style.background = hex;
  magnifierCoords.textContent = `${physicalX}, ${physicalY}`;
  placeMagnifier();
}

function updateWindowChip(): void {
  if (hoveredWindow === null) {
    windowChip.style.display = "none";
    return;
  }
  windowTitle.textContent = hoveredWindow.title.length > 0 ? hoveredWindow.title : "Sin título";
  windowApp.textContent = hoveredWindow.appName;
  windowChip.style.display = "block";
  const width = windowChip.offsetWidth;
  const left = clamp(pointer.x + 16, 4, Math.max(4, cssWidth - width - 4));
  const top = clamp(pointer.y + 18, 4, Math.max(4, cssHeight - 40));
  windowChip.style.left = `${left}px`;
  windowChip.style.top = `${top}px`;
}

function onPointerMove(event: PointerEvent): void {
  pointer = { x: event.clientX, y: event.clientY };

  if (editTool !== null && selection !== null && mode === "region") {
    if (toolbox.active) {
      toolbox.pointerMove(physicalPoint(pointer));
      draw();
    } else if (editTool === "select") {
      toolbox.hover(physicalPoint(pointer));
    } else {
      canvas.style.cursor = "crosshair";
    }
    updateMagnifier();
    return;
  }

  if (drag !== null) {
    if (drag.kind === "new") {
      selection = normalize(drag.start, pointer);
    } else if (drag.kind === "move") {
      selection = moveSelection(drag.origin, {
        x: pointer.x - drag.start.x,
        y: pointer.y - drag.start.y,
      });
    } else if (drag.handle !== null) {
      selection = resizeSelection(drag.origin, drag.handle, pointer);
    }
    draw();
    updateChrome();
  } else if (mode === "region") {
    const handle = handleAt(pointer);
    canvas.style.cursor = cursorFor(handle);
  }

  if (mode === "window" || (mode === "record" && drag === null)) {
    // Keep the window the user picked highlighted while the confirmation is pending.
    hoveredWindow = mode === "record" && drag === null && pickedWindow !== null
      ? pickedWindow
      : windowAt(pointer);
    draw();
    updateWindowChip();
    return;
  }

  updateMagnifier();
}

function onPointerDown(event: PointerEvent): void {
  if (event.button !== 0) {
    return;
  }
  pointer = { x: event.clientX, y: event.clientY };
  if (mode === "record") {
    // A new drag or click replaces the pending window confirmation.
    pickedWindow = null;
    pickedPoint = null;
  }

  if (mode === "window") {
    const target = windowAt(pointer);
    if (target === null) {
      return;
    }
    void confirmWindow();
    return;
  }

  if (editTool !== null && selection !== null && mode === "region") {
    toolbox.pointerDown(editTool, physicalPoint(pointer));
    draw();
    return;
  }

  const handle = handleAt(pointer);
  if (handle !== null && selection !== null) {
    drag = { kind: "resize", handle, start: pointer, origin: selection };
    return;
  }
  if (selection !== null && pointInRect(pointer, selection)) {
    drag = { kind: "move", handle: null, start: pointer, origin: selection };
    return;
  }

  drag = {
    kind: "new",
    handle: null,
    start: pointer,
    origin: { x: pointer.x, y: pointer.y, width: 0, height: 0 },
  };
  selection = { x: pointer.x, y: pointer.y, width: 0, height: 0 };
  draw();
  updateChrome();
}

function onPointerUp(event: PointerEvent): void {
  if (editTool !== null && selection !== null && mode === "region" && toolbox.active) {
    pointer = { x: event.clientX, y: event.clientY };
    toolbox.pointerUp(physicalPoint(pointer));
    draw();
    updateChrome();
    updateMagnifier();
    return;
  }
  if (drag === null) {
    return;
  }
  pointer = { x: event.clientX, y: event.clientY };
  const wasNew = drag.kind === "new";
  drag = null;
  if (wasNew && selection !== null && (selection.width < MIN_SELECTION || selection.height < MIN_SELECTION)) {
    selection = null;
  }
  // A click without a drag only *picks* the window under the cursor: starting a recording
  // needs an explicit confirmation (Enter or the Grabar button), never a stray click.
  if (mode === "record" && wasNew && selection === null) {
    const target = windowAt(pointer);
    if (target !== null) {
      pickedWindow = target;
      pickedPoint = { x: pointer.x, y: pointer.y };
      hoveredWindow = target;
    }
  }
  if (mode === "record" && wasNew && selection !== null) {
    pickedWindow = null;
    pickedPoint = null;
  }
  draw();
  updateChrome();
  if (mode === "region") {
    updateMagnifier();
  }
}

function nudge(deltaX: number, deltaY: number): void {
  if (selection === null) {
    return;
  }
  selection = {
    x: clamp(selection.x + deltaX, 0, cssWidth - selection.width),
    y: clamp(selection.y + deltaY, 0, cssHeight - selection.height),
    width: selection.width,
    height: selection.height,
  };
  draw();
  updateChrome();
}

async function confirm(intent: CaptureIntent, post: PostAction | null = null): Promise<void> {
  const physical = physicalSelection();
  if (physical === null || busy) {
    return;
  }
  busy = true;
  syncQuickButtons();
  try {
    if (shapes.length === 0) {
      await finishRegion(monitorIndex, physical, intent, post);
    } else {
      // Shapes are flattened here, at native resolution, so Rust only decodes the PNG.
      const png = await flattenSelection(physical);
      await finishRegionEdited(monitorIndex, png, physical, intent, post);
    }
  } catch (error) {
    busy = false;
    syncQuickButtons();
    logError("confirmar selección", error);
  }
}

async function confirmWindow(): Promise<void> {
  if (busy) {
    return;
  }
  busy = true;
  try {
    await finishWindow(monitorIndex, toPhysicalX(pointer.x), toPhysicalY(pointer.y));
  } catch (error) {
    busy = false;
    logError("capturar ventana", error);
  }
}

function cancel(): void {
  if (busy) {
    return;
  }
  busy = true;
  cancelRegion().catch((error: unknown) => {
    busy = false;
    logError("cancelar", error);
  });
}

async function copyColour(): Promise<void> {
  if (magnifier.hidden) {
    return;
  }
  try {
    await copyText(magnifierHex.textContent ?? "");
  } catch (error) {
    logError("copiar color", error);
  }
}

async function confirmRecordRegion(): Promise<void> {
  if (selection === null || busy) {
    return;
  }
  busy = true;
  const physical: Rect = {
    x: toPhysicalX(selection.x),
    y: toPhysicalY(selection.y),
    width: Math.max(1, Math.round(selection.width * scaleX)),
    height: Math.max(1, Math.round(selection.height * scaleY)),
  };
  try {
    await finishRecordRegion(monitorIndex, physical, recordAudio, recordFps);
  } catch (error) {
    busy = false;
    logError("grabar región", error);
  }
}

async function confirmRecordWindow(): Promise<void> {
  if (busy || pickedPoint === null) {
    return;
  }
  const point = pickedPoint;
  busy = true;
  try {
    await finishRecordWindow(
      monitorIndex,
      toPhysicalX(point.x),
      toPhysicalY(point.y),
      recordAudio,
      recordFps,
    );
  } catch (error) {
    busy = false;
    logError("grabar ventana", error);
  }
}

async function confirmRecordFullscreen(): Promise<void> {
  if (busy) {
    return;
  }
  busy = true;
  try {
    await finishRecordFullscreen(monitorIndex, recordAudio, recordFps);
  } catch (error) {
    busy = false;
    logError("grabar monitor", error);
  }
}

function confirmRecordSelection(): void {
  if (selection !== null) {
    void confirmRecordRegion();
  } else {
    void confirmRecordWindow();
  }
}

function cancelRecord(): void {
  if (busy) {
    return;
  }
  busy = true;
  cancelRecordSelection().catch((error: unknown) => {
    busy = false;
    logError("cancelar grabación", error);
  });
}

function onKeyDown(event: KeyboardEvent): void {
  const step = event.shiftKey ? 10 : 1;

  if (mode === "record") {
    switch (event.key) {
      case "Escape":
        event.preventDefault();
        cancelRecord();
        return;
      case "f":
      case "F":
        event.preventDefault();
        void confirmRecordFullscreen();
        return;
      case "Enter":
        event.preventDefault();
        confirmRecordSelection();
        return;
      case "ArrowLeft":
        event.preventDefault();
        nudge(-step, 0);
        return;
      case "ArrowRight":
        event.preventDefault();
        nudge(step, 0);
        return;
      case "ArrowUp":
        event.preventDefault();
        nudge(0, -step);
        return;
      case "ArrowDown":
        event.preventDefault();
        nudge(0, step);
        return;
      default:
        return;
    }
  }

  switch (event.key) {
    case "Escape":
      event.preventDefault();
      if (!censorPopover.hidden) {
        closeCensorPopover();
        break;
      }
      // First Esc leaves the quick tool; a second one closes the overlay.
      if (editTool !== null || selectedId !== null) {
        clearEditing();
        break;
      }
      cancel();
      break;
    case "Enter":
      event.preventDefault();
      if (mode === "window") {
        void confirmWindow();
      } else {
        void confirm("both");
      }
      break;
    case "ArrowLeft":
      event.preventDefault();
      nudge(-step, 0);
      break;
    case "ArrowRight":
      event.preventDefault();
      nudge(step, 0);
      break;
    case "ArrowUp":
      event.preventDefault();
      nudge(0, -step);
      break;
    case "ArrowDown":
      event.preventDefault();
      nudge(0, step);
      break;
    case "c":
    case "C":
      if (!event.ctrlKey && !event.metaKey) {
        event.preventDefault();
        void copyColour();
      }
      break;
    default:
      break;
  }
}

function wire(): void {
  canvas.addEventListener("pointermove", onPointerMove);
  canvas.addEventListener("pointerdown", onPointerDown);
  canvas.addEventListener("pointerup", onPointerUp);
  canvas.addEventListener("pointerleave", () => {
    magnifier.hidden = true;
    magnifierInfo.style.display = "none";
    // A shape drag left half-way (pointer released outside) is dropped, never committed.
    if (editTool !== null && toolbox.active) {
      toolbox.cancel();
      draft = null;
      preview = null;
      draw();
    }
  });
  canvas.addEventListener("dblclick", (event) => {
    if (mode !== "region" || selection === null || editTool !== null) {
      return;
    }
    const point = { x: event.clientX, y: event.clientY };
    if (pointInRect(point, selection)) {
      void confirm("both");
    }
  });

  mini.querySelectorAll<HTMLButtonElement>("[data-intent]").forEach((button) => {
    button.addEventListener("click", () => {
      const intent = button.dataset["intent"];
      if (intent === "copy" || intent === "save" || intent === "both") {
        void confirm(intent);
      }
    });
  });
  mini.querySelectorAll<HTMLButtonElement>("[data-post]").forEach((button) => {
    button.addEventListener("click", () => {
      const post = button.dataset["post"];
      if (post === "edit" || post === "pin" || post === "ocr") {
        // Handoff: the editor/pin/OCR gets the pixels, nothing is saved automatically.
        void confirm("handoff", post);
      }
    });
  });
  mini.querySelectorAll<HTMLButtonElement>("[data-quick]").forEach((button) => {
    button.addEventListener("click", () => {
      const quick = button.dataset["quick"] ?? "";
      if (quick === "sticker") {
        toggleStickerPopover();
        return;
      }
      if (quick === "redact") {
        // Second click on the armed censor tool disarms it instead of reopening the menu.
        if (editTool === "redact") {
          setEditTool(null);
        } else {
          toggleCensorPopover();
        }
        return;
      }
      if (isQuickTool(quick)) {
        setEditTool(quick);
      }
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

  mini.querySelector<HTMLButtonElement>('[data-action="recrop"]')?.addEventListener("click", recrop);
  mini.querySelector<HTMLButtonElement>('[data-action="undo"]')?.addEventListener("click", undoEdit);
  mini.querySelector<HTMLButtonElement>('[data-action="cancel"]')?.addEventListener("click", cancel);

  stickerPopover.querySelectorAll<HTMLButtonElement>("[data-emoji]").forEach((button) => {
    button.addEventListener("click", () => {
      insertSticker(button.dataset["emoji"] ?? "", null);
    });
  });
  byId<HTMLButtonElement>("sticker-file").addEventListener("click", () => {
    void pickStickerImage().catch((error: unknown) => logError("elegir imagen", error));
  });

  recMini.querySelectorAll<HTMLButtonElement>("[data-record]").forEach((button) => {
    button.addEventListener("click", () => {
      switch (button.dataset["record"]) {
        case "go":
          confirmRecordSelection();
          break;
        case "fullscreen":
          void confirmRecordFullscreen();
          break;
        case "cancel":
          cancelRecord();
          break;
        default:
          break;
      }
    });
  });
  recAudio.addEventListener("change", () => {
    recordAudio = recAudio.value as AudioMode;
  });
  recFps.addEventListener("change", () => {
    recordFps = recFps.value === "60" ? 60 : 30;
  });

  document.addEventListener("keydown", onKeyDown);
}

function resize(): void {
  cssWidth = window.innerWidth;
  cssHeight = window.innerHeight;
  const ratio = window.devicePixelRatio > 0 ? window.devicePixelRatio : 1;
  canvas.width = Math.round(cssWidth * ratio);
  canvas.height = Math.round(cssHeight * ratio);
  ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
  scaleX = frameWidth / Math.max(1, cssWidth);
  scaleY = frameHeight / Math.max(1, cssHeight);
  draw();
  updateChrome();
}

async function loadFrame(): Promise<void> {
  const bytes = await getOverlayFrame(monitorIndex);
  const blob = new Blob([bytes], { type: "image/png" });
  const bitmap = await createImageBitmap(blob);

  sourceCanvas.width = bitmap.width;
  sourceCanvas.height = bitmap.height;
  frameWidth = bitmap.width;
  frameHeight = bitmap.height;
  sourceContext?.drawImage(bitmap, 0, 0);
  bitmap.close();
}

function reveal(): void {
  let done = false;
  const show = (): void => {
    if (done) {
      return;
    }
    done = true;
    overlayReady(monitorIndex).catch((error: unknown) => logError("mostrar overlay", error));
  };
  // rAF needs a paint; hidden webviews may not composite, so keep a timer fallback.
  window.requestAnimationFrame(() => window.requestAnimationFrame(show));
  window.setTimeout(show, 250);
}

async function init(): Promise<void> {
  mountIcons();
  wire();

  const label = getCurrentWindow().label;
  const parsed = Number.parseInt(label.replace("overlay-", ""), 10);
  monitorIndex = Number.isNaN(parsed) ? 0 : parsed;

  const info = await getOverlayInfo(monitorIndex);
  mode = info.mode;
  monitor = info.monitor.rect;
  windows = info.windows;
  frameWidth = info.frameWidth;
  frameHeight = info.frameHeight;

  if (mode === "record") {
    try {
      const settings = await getSettings();
      recordAudio = settings.defaultAudioMode;
      recordFps = settings.fps >= 55 ? 60 : 30;
      recAudio.value = recordAudio;
      recFps.value = String(recordFps);
    } catch (error) {
      logError("cargar ajustes de grabación", error);
    }
  }

  await loadFrame();
  resize();
  renderHint();
  syncQuickButtons();
  syncCensorMenu();
  window.addEventListener("resize", resize);

  reveal();
}

void init().catch((error: unknown) => {
  logError("inicializar", error);
  cancel();
});
