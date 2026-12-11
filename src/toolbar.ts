import { listen } from "@tauri-apps/api/event";
import { LogicalSize } from "@tauri-apps/api/dpi";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  getSettings,
  hideToolbar,
  runAction,
  saveSettings,
  setCaptureDelay,
  type ActionName,
  type AudioMode,
  type RecordingInfo,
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

/** Window is exactly the bar plus 4px of shadow room; tooltips grow it on demand. */
const BAR_WIDTH = 468;
const BAR_HEIGHT = 60;
const TOOLTIP_EXTRA = 34;

let settings: Settings | null = null;
let audioMode: AudioMode = "none";
let delayIndex = 0;
let countdownTimer = 0;
let tooltipTimer = 0;
let recording = false;
let recordBase = 0;
let recordBaseAt = 0;
let recordPaused = false;
let recordClock = 0;

const appWindow = getCurrentWindow();

function byId<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (node === null) {
    throw new Error(`Elemento #${id} no encontrado en toolbar.html`);
  }
  return node as T;
}

const bar = byId<HTMLDivElement>("bar");
const recordButton = byId<HTMLButtonElement>("btn-record");
const recordTimer = byId<HTMLSpanElement>("rec-timer");
const audioButton = byId<HTMLButtonElement>("btn-audio");
const delayButton = byId<HTMLButtonElement>("btn-delay");
const delayLabel = byId<HTMLSpanElement>("delay-label");
const countdown = byId<HTMLDivElement>("countdown");
const countdownValue = byId<HTMLSpanElement>("countdown-value");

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
  if (!recording) {
    setTooltip("btn-record", tooltip(`Grabar (${AUDIO_LABEL[audioMode]})`, next.hotkeyToggleRecording));
  }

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

/* --- Recording state ---------------------------------------------------- */

function formatClock(totalSeconds: number): string {
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = Math.max(0, totalSeconds % 60);
  return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}

function paintClock(): void {
  if (!recording) {
    recordTimer.textContent = "00:00";
    return;
  }
  const elapsed = recordPaused
    ? recordBase
    : recordBase + Math.floor((Date.now() - recordBaseAt) / 1000);
  recordTimer.textContent = formatClock(elapsed);
}

function renderRecording(info: RecordingInfo): void {
  recording = info.recording;
  recordPaused = info.paused;
  recordBase = info.elapsedSeconds;
  recordBaseAt = Date.now();

  window.clearInterval(recordClock);
  recordButton.classList.toggle("is-recording", recording);
  bar.classList.toggle("is-recording", recording);
  recordTimer.hidden = !recording;
  recordTimer.classList.toggle("is-paused", recording && recordPaused);
  recordButton.dataset["tooltip"] = recording
    ? "Detener grabación"
    : tooltip(`Grabar (${AUDIO_LABEL[audioMode]})`, settings?.hotkeyToggleRecording ?? "");

  paintClock();
  if (recording && !recordPaused) {
    recordClock = window.setInterval(paintClock, 500);
  }
}

function currentDelay(): number {
  return DELAYS[delayIndex] ?? 0;
}

function renderDelay(): void {
  const seconds = currentDelay();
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

/* --- Countdown badge ---------------------------------------------------- */

function hideCountdown(): void {
  window.clearInterval(countdownTimer);
  countdown.classList.remove("is-visible", "is-error");
}

function startCountdown(seconds: number): void {
  const total = Math.max(1, Math.round(seconds));
  window.clearInterval(countdownTimer);
  countdown.classList.remove("is-error");
  countdown.classList.add("is-visible");
  countdownValue.textContent = String(total);

  let remaining = total;
  countdownTimer = window.setInterval(() => {
    remaining -= 1;
    if (remaining <= 0) {
      hideCountdown();
      return;
    }
    countdownValue.textContent = String(remaining);
  }, 1000);
}

function showFailure(message: string): void {
  window.clearInterval(countdownTimer);
  countdown.classList.add("is-visible", "is-error");
  countdownValue.textContent = "!";
  countdown.title = message;
  countdownTimer = window.setInterval(hideCountdown, 3000);
}

/* --- Tooltip room ------------------------------------------------------- */

function setBarHeight(height: number): void {
  appWindow
    .setSize(new LogicalSize(BAR_WIDTH, height))
    .catch((error: unknown) => logError("redimensionar la barra", error));
}

function growForTooltip(): void {
  window.clearTimeout(tooltipTimer);
  setBarHeight(BAR_HEIGHT + TOOLTIP_EXTRA);
}

function shrinkAfterTooltip(): void {
  window.clearTimeout(tooltipTimer);
  tooltipTimer = window.setTimeout(() => setBarHeight(BAR_HEIGHT), 160);
}

function wireTooltips(): void {
  document.querySelectorAll<HTMLElement>("[data-tooltip]").forEach((node) => {
    node.addEventListener("pointerenter", growForTooltip);
    node.addEventListener("pointerleave", shrinkAfterTooltip);
    node.addEventListener("focusin", growForTooltip);
    node.addEventListener("focusout", shrinkAfterTooltip);
  });
}

/* --- Wiring ------------------------------------------------------------- */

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
    if (!recording) {
      recordButton.dataset["tooltip"] = tooltip(`Grabar (${AUDIO_LABEL[next]})`, settings?.hotkeyToggleRecording ?? "");
    }
    void persist({ defaultAudioMode: next });
  });

  delayButton.addEventListener("click", () => {
    delayIndex = (delayIndex + 1) % DELAYS.length;
    renderDelay();
    setCaptureDelay(currentDelay()).catch((error: unknown) => logError("fijar retardo", error));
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
      // The capture flow hides the toolbar on every capture; keep the size minimal.
      setBarHeight(BAR_HEIGHT);
    }
  });

  void listen<Settings>("settings-changed", (event) => applySettings(event.payload)).catch(
    (error: unknown) => logError("escuchar settings-changed", error),
  );
  void listen<number>("capture-countdown", (event) => startCountdown(event.payload)).catch(
    (error: unknown) => logError("escuchar capture-countdown", error),
  );
  void listen<string>("capture-failed", (event) => showFailure(event.payload)).catch(
    (error: unknown) => logError("escuchar capture-failed", error),
  );
  void listen<RecordingInfo>("recording-state", (event) => renderRecording(event.payload)).catch(
    (error: unknown) => logError("escuchar recording-state", error),
  );

  wireTooltips();
}

async function init(): Promise<void> {
  byId("brand-mark").innerHTML = LOGO_MARK;
  mountIcons();
  wire();
  renderDelay();
  setBarHeight(BAR_HEIGHT);
  setCaptureDelay(currentDelay()).catch((error: unknown) => logError("fijar retardo", error));

  try {
    applySettings(await getSettings());
  } catch (error) {
    logError("cargar ajustes", error);
  }
}

void init();
