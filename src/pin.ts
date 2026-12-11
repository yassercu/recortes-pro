/**
 * Pinned image window (SPEC §5).
 *
 * Frameless, transparent and always on top. Drag anywhere to move, wheel to zoom (the
 * window is resized keeping the aspect ratio), Ctrl+wheel for opacity, right click for the
 * context menu, Esc or double click to close.
 */
import { LogicalSize } from "@tauri-apps/api/dpi";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { copyCapture, getCapturePng, openEditor, saveCapture } from "./lib/api";

const MIN_ZOOM = 0.1;
const MAX_ZOOM = 4;
const ZOOM_STEP = 1.1;
const MIN_OPACITY = 20;
const MAX_OPACITY = 100;
const OPACITY_STEP = 10;

function byId<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (node === null) {
    throw new Error(`Elemento #${id} no encontrado en pin.html`);
  }
  return node as T;
}

function logError(scope: string, error: unknown): void {
  console.error(`[pin] ${scope}`, error);
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

const appWindow = getCurrentWindow();
const frame = byId<HTMLDivElement>("frame");
const image = byId<HTMLImageElement>("image");
const menu = byId<HTMLDivElement>("menu");
const slider = byId<HTMLInputElement>("opacity");
const toastNode = byId<HTMLDivElement>("toast");

let captureId = 0;
let baseSize = { width: 320, height: 200 };
let zoom = 1;
let opacity = MAX_OPACITY;
let toastTimer = 0;
let objectUrl: string | null = null;

function setOpacity(next: number): void {
  opacity = clamp(Math.round(next), MIN_OPACITY, MAX_OPACITY);
  frame.style.opacity = String(opacity / 100);
  slider.value = String(opacity);
}

function applyZoom(): void {
  const width = Math.max(40, Math.round(baseSize.width * zoom));
  const height = Math.max(30, Math.round(baseSize.height * zoom));
  appWindow
    .setSize(new LogicalSize(width, height))
    .catch((error: unknown) => logError("redimensionar", error));
}

function toast(message: string, isError = false): void {
  window.clearTimeout(toastTimer);
  toastNode.textContent = message;
  toastNode.hidden = false;
  toastNode.classList.toggle("is-error", isError);
  toastTimer = window.setTimeout(() => {
    toastNode.hidden = true;
  }, 1600);
}

function showMenu(x: number, y: number): void {
  menu.hidden = false;
  const width = menu.offsetWidth;
  const height = menu.offsetHeight;
  const left = clamp(x, 4, Math.max(4, window.innerWidth - width - 4));
  const top = clamp(y, 4, Math.max(4, window.innerHeight - height - 4));
  menu.style.left = `${left}px`;
  menu.style.top = `${top}px`;
}

function hideMenu(): void {
  menu.hidden = true;
}

function closeSelf(): void {
  hideMenu();
  appWindow.close().catch((error: unknown) => logError("cerrar", error));
}

async function withAction(task: () => Promise<void>): Promise<void> {
  try {
    await task();
  } catch (error) {
    logError("acción", error);
    toast("No se pudo completar la acción", true);
  }
}

function runCopy(): void {
  void withAction(async () => {
    await copyCapture(captureId);
    toast("Copiada");
  });
}

function runSave(): void {
  void withAction(async () => {
    await saveCapture(captureId);
    toast("Guardada");
  });
}

function runEdit(): void {
  void withAction(async () => {
    await openEditor(captureId);
    hideMenu();
  });
}

function wire(): void {
  image.addEventListener("dblclick", closeSelf);
  frame.addEventListener("contextmenu", (event) => {
    event.preventDefault();
    showMenu(event.clientX, event.clientY);
  });

  menu.addEventListener("click", (event) => {
    const target = event.target;
    const button = target instanceof HTMLElement ? target.closest<HTMLButtonElement>("[data-action]") : null;
    if (button === null) {
      return;
    }
    switch (button.dataset["action"]) {
      case "copy":
        runCopy();
        hideMenu();
        break;
      case "save":
        runSave();
        hideMenu();
        break;
      case "edit":
        runEdit();
        break;
      case "close":
        closeSelf();
        break;
      default:
        break;
    }
  });

  slider.addEventListener("input", () => {
    setOpacity(Number(slider.value));
  });

  document.addEventListener("pointerdown", (event) => {
    if (!menu.hidden && event.target instanceof Node && !menu.contains(event.target)) {
      hideMenu();
    }
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      event.preventDefault();
      if (menu.hidden) {
        closeSelf();
      } else {
        hideMenu();
      }
    }
  });

  window.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      if (event.ctrlKey) {
        setOpacity(opacity + (event.deltaY < 0 ? OPACITY_STEP : -OPACITY_STEP));
        return;
      }
      zoom = clamp(zoom * (event.deltaY < 0 ? ZOOM_STEP : 1 / ZOOM_STEP), MIN_ZOOM, MAX_ZOOM);
      applyZoom();
    },
    { passive: false },
  );

  window.addEventListener("resize", () => {
    // Keep the menu usable when the window shrinks under it.
    if (!menu.hidden) {
      showMenu(menu.offsetLeft, menu.offsetTop);
    }
  });
}

async function init(): Promise<void> {
  const params = new URLSearchParams(window.location.search);
  const parsed = Number.parseInt(params.get("id") ?? "", 10);
  if (!Number.isFinite(parsed) || parsed <= 0) {
    throw new Error("pin.html necesita un id de captura");
  }
  captureId = parsed;

  const bytes = await getCapturePng(captureId);
  const blob = new Blob([bytes], { type: "image/png" });
  if (objectUrl !== null) {
    URL.revokeObjectURL(objectUrl);
  }
  objectUrl = URL.createObjectURL(blob);
  image.src = objectUrl;

  const size = await appWindow.innerSize();
  const scale = await appWindow.scaleFactor();
  const factor = scale > 0 ? scale : 1;
  baseSize = { width: size.width / factor, height: size.height / factor };

  setOpacity(MAX_OPACITY);
  wire();
}

void init().catch((error: unknown) => {
  logError("inicializar", error);
  toast("No se pudo cargar la imagen", true);
});
