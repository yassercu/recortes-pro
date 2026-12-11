/** Recording control bar: timer, pause/resume, stop and cancel. */
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  cancelRecording,
  getRecordingState,
  pauseRecording,
  resumeRecording,
  stopRecording,
  type AudioMode,
  type RecordingInfo,
} from "./lib/api";
import { ICONS, mountIcons } from "./lib/icons";

const AUDIO_LABEL: Readonly<Record<AudioMode, string>> = {
  none: "Sin audio",
  system: "Audio del sistema",
  microphone: "Micrófono",
  both: "Sistema + micrófono",
};

let paused = false;
let base = 0;
let baseAt = 0;
let clock = 0;

function byId<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (node === null) {
    throw new Error(`Elemento #${id} no encontrado en recbar.html`);
  }
  return node as T;
}

function logError(scope: string, error: unknown): void {
  console.error(`[recbar] ${scope}`, error);
}

const timer = byId<HTMLSpanElement>("rec-clock");
const pauseButton = byId<HTMLButtonElement>("btn-pause");
const pauseIcon = byId<HTMLSpanElement>("icon-pause");
const audioBadge = byId<HTMLSpanElement>("rec-audio");
const audioIcon = byId<HTMLSpanElement>("rec-audio-icon");

function formatClock(totalSeconds: number): string {
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = Math.max(0, totalSeconds % 60);
  return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}

function paint(): void {
  const elapsed = paused ? base : base + Math.floor((Date.now() - baseAt) / 1000);
  timer.textContent = formatClock(elapsed);
  timer.classList.toggle("is-paused", paused);
}

function renderPause(): void {
  pauseIcon.innerHTML = paused ? ICONS.play : ICONS.pause;
  pauseButton.title = paused ? "Reanudar la grabación" : "Pausar la grabación";
  byId("rec-dot").classList.toggle("is-paused", paused);
  window.clearInterval(clock);
  paint();
  if (!paused) {
    clock = window.setInterval(paint, 500);
  }
}

function renderAudio(mode: AudioMode): void {
  audioBadge.title = AUDIO_LABEL[mode];
  audioIcon.innerHTML = mode === "microphone" ? ICONS.mic : ICONS.volume;
  audioBadge.classList.toggle("is-muted", mode === "none");
}

function applyState(info: RecordingInfo): void {
  if (!info.recording) {
    window.clearInterval(clock);
    getCurrentWindow()
      .close()
      .catch((error: unknown) => logError("cerrar la barra", error));
    return;
  }
  paused = info.paused;
  base = info.elapsedSeconds;
  baseAt = Date.now();
  renderAudio(info.audio);
  renderPause();
}

function closeSelf(): void {
  window.clearInterval(clock);
  getCurrentWindow()
    .close()
    .catch((error: unknown) => logError("cerrar la barra", error));
}

function wire(): void {
  pauseButton.addEventListener("click", () => {
    const action = paused ? resumeRecording() : pauseRecording();
    action.catch((error: unknown) => logError("alternar pausa", error));
  });

  byId<HTMLButtonElement>("btn-stop").addEventListener("click", () => {
    stopRecording()
      .catch((error: unknown) => logError("detener", error))
      .finally(closeSelf);
  });

  byId<HTMLButtonElement>("btn-cancel").addEventListener("click", () => {
    cancelRecording()
      .catch((error: unknown) => logError("cancelar", error))
      .finally(closeSelf);
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      event.preventDefault();
      closeSelf();
    }
  });

  void listen<RecordingInfo>("recording-state", (event) => applyState(event.payload)).catch(
    (error: unknown) => logError("escuchar recording-state", error),
  );
}

async function init(): Promise<void> {
  mountIcons();
  wire();
  try {
    applyState(await getRecordingState());
  } catch (error) {
    logError("leer el estado de grabación", error);
  }
}

void init().catch((error: unknown) => logError("inicializar", error));
