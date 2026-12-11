/** Capture toast: preview + quick actions, auto-closing after 5 s unless hovered. */
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  copyLastCapture,
  getLastCapture,
  getThumbPreview,
  openCaptureFolder,
  openEditor,
  openPin,
  runOcr,
  type CaptureRecord,
} from "./lib/api";
import { mountIcons } from "./lib/icons";

const AUTO_CLOSE_MS = 5000;

let timer = 0;
let hovered = false;
let previewUrl: string | null = null;
let lastId = 0;

function byId<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (node === null) {
    throw new Error(`Elemento #${id} no encontrado en thumb.html`);
  }
  return node as T;
}

function logError(scope: string, error: unknown): void {
  console.error(`[thumb] ${scope}`, error);
}

const card = byId<HTMLDivElement>("card");
const preview = byId<HTMLImageElement>("preview");
const badge = byId<HTMLSpanElement>("badge");
const dims = byId<HTMLSpanElement>("dims");
const name = byId<HTMLSpanElement>("name");

function closeSelf(): void {
  window.clearTimeout(timer);
  getCurrentWindow()
    .close()
    .catch((error: unknown) => logError("cerrar miniatura", error));
}

function scheduleClose(): void {
  window.clearTimeout(timer);
  if (hovered) {
    return;
  }
  timer = window.setTimeout(closeSelf, AUTO_CLOSE_MS);
}

function replayAnimation(): void {
  card.classList.remove("is-in");
  void card.offsetWidth;
  card.classList.add("is-in");
}

function fileName(path: string | null): string {
  if (path === null) {
    return "Solo en el portapapeles";
  }
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] ?? path;
}

async function refresh(record: CaptureRecord | null): Promise<void> {
  try {
    const bytes = await getThumbPreview();
    if (bytes.byteLength === 0) {
      return;
    }
    const blob = new Blob([bytes], { type: "image/png" });
    if (previewUrl !== null) {
      URL.revokeObjectURL(previewUrl);
    }
    previewUrl = URL.createObjectURL(blob);
    preview.src = previewUrl;
  } catch (error) {
    logError("cargar la vista previa", error);
  }

  if (record !== null) {
    lastId = record.id;
    dims.textContent = `${record.width} × ${record.height}`;
    name.textContent = fileName(record.path);
    badge.textContent = record.copied ? "Copiada" : record.path !== null ? "Guardada" : "Captura lista";
  }

  replayAnimation();
  scheduleClose();
}

function flash(message: string): void {
  const previous = badge.textContent;
  badge.textContent = message;
  window.setTimeout(() => {
    badge.textContent = previous;
  }, 1400);
}

function wire(): void {
  card.addEventListener("pointerenter", () => {
    hovered = true;
    window.clearTimeout(timer);
  });
  card.addEventListener("pointerleave", () => {
    hovered = false;
    scheduleClose();
  });

  byId<HTMLButtonElement>("btn-folder").addEventListener("click", () => {
    openCaptureFolder().catch((error: unknown) => logError("abrir carpeta", error));
  });
  byId<HTMLButtonElement>("btn-copy").addEventListener("click", () => {
    copyLastCapture()
      .then(() => flash("Copiada"))
      .catch((error: unknown) => logError("copiar", error));
  });

  byId<HTMLButtonElement>("btn-edit").addEventListener("click", () => {
    if (lastId === 0) {
      return;
    }
    openEditor(lastId)
      .then(closeSelf)
      .catch((error: unknown) => logError("abrir editor", error));
  });

  byId<HTMLButtonElement>("btn-pin").addEventListener("click", () => {
    if (lastId === 0) {
      return;
    }
    openPin(lastId)
      .then(closeSelf)
      .catch((error: unknown) => logError("fijar imagen", error));
  });

  byId<HTMLButtonElement>("btn-ocr").addEventListener("click", () => {
    if (lastId === 0) {
      return;
    }
    runOcr(lastId)
      .then((summary) => flash(`OCR: ${summary.lines} líneas`))
      .catch((error: unknown) => logError("ocr", error));
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      event.preventDefault();
      closeSelf();
    }
  });

  void listen<CaptureRecord>("thumb-update", (event) => {
    void refresh(event.payload);
  }).catch((error: unknown) => logError("escuchar thumb-update", error));
}

async function init(): Promise<void> {
  mountIcons();
  wire();
  const record = await getLastCapture().catch((error: unknown) => {
    logError("leer la última captura", error);
    return null;
  });
  await refresh(record);
}

void init().catch((error: unknown) => logError("inicializar", error));
