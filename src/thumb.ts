/** Capture/recording toast: preview + quick actions, auto-closing unless hovered. */
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  copyLastCapture,
  getLastCapture,
  getThumbPreview,
  openCaptureFolder,
  openEditor,
  openPin,
  playRecording,
  revealRecording,
  runOcr,
  type CaptureRecord,
  type VideoPayload,
} from "./lib/api";
import { mountIcons } from "./lib/icons";

const AUTO_CLOSE_MS = 5000;
const VIDEO_CLOSE_MS = 8000;

let timer = 0;
let hovered = false;
let previewUrl: string | null = null;
let lastId = 0;
let videoPath: string | null = null;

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
const videoArt = byId<HTMLDivElement>("video-art");
const badge = byId<HTMLSpanElement>("badge");
const dims = byId<HTMLSpanElement>("dims");
const name = byId<HTMLSpanElement>("name");
const playButton = byId<HTMLButtonElement>("btn-play");
const copyButton = byId<HTMLButtonElement>("btn-copy");
const editButton = byId<HTMLButtonElement>("btn-edit");
const pinButton = byId<HTMLButtonElement>("btn-pin");
const ocrButton = byId<HTMLButtonElement>("btn-ocr");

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
  timer = window.setTimeout(closeSelf, videoPath !== null ? VIDEO_CLOSE_MS : AUTO_CLOSE_MS);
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

/** Hides the image-only controls so the toast works for videos too. */
function setVideoMode(active: boolean): void {
  preview.hidden = active;
  videoArt.hidden = !active;
  playButton.hidden = !active;
  copyButton.hidden = active;
  editButton.hidden = active;
  pinButton.hidden = active;
  ocrButton.hidden = active;
}

function showVideo(payload: VideoPayload): void {
  videoPath = payload.path;
  setVideoMode(true);
  badge.textContent = "Grabación guardada";
  dims.textContent = "Vídeo";
  name.textContent = payload.name;
  replayAnimation();
  scheduleClose();
}

async function refresh(record: CaptureRecord | null): Promise<void> {
  videoPath = null;
  setVideoMode(false);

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
    if (videoPath !== null) {
      revealRecording(videoPath).catch((error: unknown) => logError("abrir carpeta", error));
      return;
    }
    openCaptureFolder().catch((error: unknown) => logError("abrir carpeta", error));
  });

  playButton.addEventListener("click", () => {
    if (videoPath === null) {
      return;
    }
    playRecording(videoPath)
      .then(closeSelf)
      .catch((error: unknown) => logError("reproducir", error));
  });

  copyButton.addEventListener("click", () => {
    copyLastCapture()
      .then(() => flash("Copiada"))
      .catch((error: unknown) => logError("copiar", error));
  });

  editButton.addEventListener("click", () => {
    if (lastId === 0) {
      return;
    }
    openEditor(lastId)
      .then(closeSelf)
      .catch((error: unknown) => logError("abrir editor", error));
  });

  pinButton.addEventListener("click", () => {
    if (lastId === 0) {
      return;
    }
    openPin(lastId)
      .then(closeSelf)
      .catch((error: unknown) => logError("fijar imagen", error));
  });

  ocrButton.addEventListener("click", () => {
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

  void listen<VideoPayload>("thumb-video", (event) => showVideo(event.payload)).catch(
    (error: unknown) => logError("escuchar thumb-video", error),
  );
  void listen<CaptureRecord>("thumb-update", (event) => {
    void refresh(event.payload);
  }).catch((error: unknown) => logError("escuchar thumb-update", error));
}

async function init(): Promise<void> {
  mountIcons();
  setVideoMode(false);
  wire();
  const record = await getLastCapture().catch((error: unknown) => {
    logError("leer la última captura", error);
    return null;
  });
  await refresh(record);
}

void init().catch((error: unknown) => logError("inicializar", error));
