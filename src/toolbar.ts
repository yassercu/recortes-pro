import { listen } from "@tauri-apps/api/event";
import {
  getSettings,
  hideToolbar,
  runAction,
  saveSettings,
  type ActionName,
  type AudioMode,
  type Settings,
} from "./lib/api";
import { LOGO_MARK, mountIcons } from "./lib/icons";

const AUDIO_ORDER: readonly AudioMode[] = ["none", "system", "microphone", "both"];
const AUDIO_LABEL: Readonly<Record<AudioMode, string>> = {
  none: "sin audio",
  system: "audio del sistema",
  microphone: "micrófono",
  both: "sistema + micrófono",
};
const DELAYS: readonly number[] = [0, 3, 5, 10];

let settings: Settings | null = null;
let audioMode: AudioMode = "none";
let delayIndex = 0;

function byId<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (node === null) {
    throw new Error(`Elemento #${id} no encontrado en toolbar.html`);
  }
  return node as T;
}

const bar = byId<HTMLDivElement>("bar");
const recordButton = byId<HTMLButtonElement>("btn-record");
const audioButton = byId<HTMLButtonElement>("btn-audio");
const delayButton = byId<HTMLButtonElement>("btn-delay");
const delayLabel = byId<HTMLSpanElement>("delay-label");

function logError(scope: string, error: unknown): void {
  console.error(`[toolbar] ${scope}`, error);
}

function tooltip(label: string, hotkey: string): string {
  return hotkey.length > 0 ? `${label} · ${hotkey}` : label;
}

function applySettings(next: Settings): void {
  settings = next;
  audioMode = next.defaultAudioMode;

  document.documentElement.style.setProperty("--brand-accent", next.accentColor);

  setTooltip("btn-region", tooltip("Región", next.hotkeyCaptureRegion));
  setTooltip("btn-window", tooltip("Ventana", next.hotkeyCaptureWindow));
  setTooltip("btn-fullscreen", tooltip("Pantalla completa", next.hotkeyCaptureFullscreen));
  setTooltip("btn-settings", tooltip("Ajustes", ""));
  setTooltip("btn-record", tooltip(`Grabar (${AUDIO_LABEL[audioMode]})`, next.hotkeyToggleRecording));

  audioButton.classList.toggle("has-audio", audioMode !== "none");
  renderAudioTooltip();
  renderDelay();
}

function setTooltip(id: string, text: string): void {
  byId(id).dataset["tooltip"] = text;
}

function renderAudioTooltip(): void {
  audioButton.dataset["tooltip"] = `Audio: ${AUDIO_LABEL[audioMode]} · clic para cambiar`;
}

function renderDelay(): void {
  const seconds = DELAYS[delayIndex] ?? 0;
  delayLabel.textContent = `${seconds}s`;
  delayButton.dataset["tooltip"] =
    seconds === 0 ? "Retardo: sin retardo" : `Retardo: ${seconds} s antes de capturar`;
}

async function persist(patch: Partial<Settings>): Promise<void> {
  if (settings === null) {
    return;
  }
  const next: Settings = { ...settings, ...patch };
  try {
    settings = await saveSettings(next);
    applySettings(settings);
  } catch (error) {
    logError("no se pudieron guardar los ajustes", error);
  }
}

function replayEntrance(): void {
  bar.classList.add("is-reentering");
  void bar.offsetWidth;
  bar.classList.remove("is-reentering");
}

function wire(): void {
  document.querySelectorAll<HTMLButtonElement>("[data-action]").forEach((button) => {
    button.addEventListener("click", () => {
      const action = button.dataset["action"] as ActionName | undefined;
      if (action === undefined) {
        return;
      }
      runAction(action).catch((error: unknown) => logError(`acción ${action}`, error));
    });
  });

  byId<HTMLButtonElement>("btn-close").addEventListener("click", () => {
    hideToolbar().catch((error: unknown) => logError("ocultar barra", error));
  });

  audioButton.addEventListener("click", () => {
    const current = AUDIO_ORDER.indexOf(audioMode);
    const next = AUDIO_ORDER[(current + 1) % AUDIO_ORDER.length] ?? "none";
    audioMode = next;
    audioButton.classList.toggle("has-audio", next !== "none");
    renderAudioTooltip();
    recordButton.dataset["tooltip"] = tooltip(`Grabar (${AUDIO_LABEL[next]})`, settings?.hotkeyToggleRecording ?? "");
    void persist({ defaultAudioMode: next });
  });

  delayButton.addEventListener("click", () => {
    delayIndex = (delayIndex + 1) % DELAYS.length;
    renderDelay();
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      event.preventDefault();
      hideToolbar().catch((error: unknown) => logError("ocultar barra", error));
    }
  });

  // Re-run the slide/fade animation every time the toolbar comes back.
  window.addEventListener("focus", replayEntrance);
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) {
      replayEntrance();
    }
  });

  void listen<Settings>("settings-changed", (event) => applySettings(event.payload)).catch(
    (error: unknown) => logError("escuchar settings-changed", error),
  );
}

async function init(): Promise<void> {
  byId("brand-mark").innerHTML = LOGO_MARK;
  mountIcons();
  wire();
  renderDelay();

  try {
    applySettings(await getSettings());
  } catch (error) {
    logError("cargar ajustes", error);
  }
}

void init();
