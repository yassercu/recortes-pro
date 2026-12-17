import { open } from "@tauri-apps/plugin-dialog";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  getPrintScreenWarning,
  getSettings,
  openAbout,
  saveSettings,
  type AudioMode,
  type ImageFormat,
  type Settings,
} from "./lib/api";
import { hotkeyFromEvent, isPlausibleHotkey } from "./lib/hotkey";
import { LOGO_MARK, mountIcons } from "./lib/icons";

const HOTKEY_FIELDS = [
  "hotkeyShowToolbar",
  "hotkeyCaptureRegion",
  "hotkeyCaptureWindow",
  "hotkeyCaptureFullscreen",
  "hotkeyToggleRecording",
  "hotkeyStopRecording",
] as const;

type HotkeyField = (typeof HOTKEY_FIELDS)[number];

const FALLBACK_ACCENT = "#C9F458";

let draft: Settings | null = null;
let recording: { field: HotkeyField; button: HTMLButtonElement } | null = null;

function byId<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (node === null) {
    throw new Error(`Elemento #${id} no encontrado en settings.html`);
  }
  return node as T;
}

const input = (id: string): HTMLInputElement => byId<HTMLInputElement>(id);
const status = byId<HTMLParagraphElement>("status");
const printScreenWarning = byId<HTMLParagraphElement>("printScreenWarning");

function setStatus(message: string, tone: "" | "ok" | "error"): void {
  status.textContent = message;
  status.classList.toggle("is-ok", tone === "ok");
  status.classList.toggle("is-error", tone === "error");
}

function renderPrintScreenWarning(message: string | null): void {
  printScreenWarning.textContent = message ?? "";
  printScreenWarning.hidden = message === null;
}

async function refreshPrintScreenWarning(): Promise<void> {
  try {
    renderPrintScreenWarning(await getPrintScreenWarning());
  } catch (error) {
    console.error("[settings] aviso de Impr Pant", error);
  }
}

function hotkeyButton(field: HotkeyField): HTMLButtonElement | null {
  return document.querySelector<HTMLButtonElement>(`[data-hotkey-field="${field}"]`);
}

function renderHotkey(field: HotkeyField, value: string): void {
  const button = hotkeyButton(field);
  if (button !== null) {
    button.textContent = value.length > 0 ? value : "Sin asignar";
  }
}

function previewAccent(color: string): void {
  document.documentElement.style.setProperty("--brand-accent", color);
}

function render(settings: Settings): void {
  draft = settings;

  for (const field of HOTKEY_FIELDS) {
    renderHotkey(field, settings[field]);
  }

  input("saveFolder").value = settings.saveFolder;
  input("filenameTemplate").value = settings.filenameTemplate;
  setRadio("imageFormat", settings.imageFormat);
  input("copyToClipboard").checked = settings.copyToClipboard;
  input("showThumbnail").checked = settings.showThumbnail;
  input("fullscreenAllMonitors").checked = settings.fullscreenAllMonitors;
  input("playSound").checked = settings.playSound;
  setRadio("fps", String(settings.fps));
  byId<HTMLSelectElement>("defaultAudioMode").value = settings.defaultAudioMode;
  input("autostart").checked = settings.autostart;
  input("replacePrintScreen").checked = settings.replacePrintScreen;
  input("accentColor").value = settings.accentColor;
  previewAccent(settings.accentColor);
}

function setRadio(name: string, value: string): void {
  document.querySelectorAll<HTMLInputElement>(`input[name="${name}"]`).forEach((radio) => {
    radio.checked = radio.value === value;
  });
}

function readRadio<T extends string>(name: string): T | null {
  const checked = document.querySelector<HTMLInputElement>(`input[name="${name}"]:checked`);
  return checked === null ? null : (checked.value as T);
}

function readForm(base: Settings): Settings {
  return {
    ...base,
    saveFolder: input("saveFolder").value.trim(),
    filenameTemplate: input("filenameTemplate").value.trim(),
    imageFormat: readRadio<ImageFormat>("imageFormat") ?? base.imageFormat,
    copyToClipboard: input("copyToClipboard").checked,
    showThumbnail: input("showThumbnail").checked,
    fullscreenAllMonitors: input("fullscreenAllMonitors").checked,
    playSound: input("playSound").checked,
    defaultAudioMode: byId<HTMLSelectElement>("defaultAudioMode").value as AudioMode,
    fps: Number.parseInt(readRadio<string>("fps") ?? "30", 10),
    autostart: input("autostart").checked,
    replacePrintScreen: input("replacePrintScreen").checked,
    accentColor: input("accentColor").value,
  };
}

function validate(settings: Settings): string | null {
  for (const field of HOTKEY_FIELDS) {
    const value = settings[field];
    if (!isPlausibleHotkey(value)) {
      return `El atajo «${value || "vacío"}» no es válido. Usa modificador + tecla.`;
    }
  }
  if (settings.saveFolder.length === 0) {
    return "Elige una carpeta de destino.";
  }
  if (settings.filenameTemplate.length === 0) {
    return "La plantilla de nombre no puede estar vacía.";
  }
  return null;
}

function startRecording(button: HTMLButtonElement, field: HotkeyField): void {
  stopRecording();
  recording = { field, button };
  button.classList.add("is-recording");
  button.textContent = "Pulsa una combinación…";
}

function stopRecording(): void {
  if (recording === null) {
    return;
  }
  recording.button.classList.remove("is-recording");
  renderHotkey(recording.field, draft?.[recording.field] ?? "");
  recording = null;
}

function wireRecorders(): void {
  for (const field of HOTKEY_FIELDS) {
    const button = hotkeyButton(field);
    if (button === null) {
      continue;
    }
    button.addEventListener("click", () => startRecording(button, field));
  }

  document.addEventListener(
    "keydown",
    (event) => {
      if (recording === null) {
        if (event.key === "Escape") {
          event.preventDefault();
          getCurrentWindow()
            .close()
            .catch((error: unknown) => console.error("[settings] cerrar ventana", error));
        }
        return;
      }

      event.preventDefault();
      event.stopPropagation();

      if (event.key === "Escape") {
        stopRecording();
        return;
      }

      const combo = hotkeyFromEvent(event);
      if (combo === null) {
        return;
      }
      if (draft !== null) {
        draft[recording.field] = combo;
      }
      recording.button.textContent = combo;
      stopRecording();
    },
    { capture: true },
  );
}

async function pickFolder(): Promise<void> {
  const defaultPath = input("saveFolder").value;
  try {
    const selected = await open({
      directory: true,
      multiple: false,
      title: "Elegir carpeta de capturas",
      defaultPath: defaultPath.length > 0 ? defaultPath : undefined,
    });
    if (typeof selected === "string") {
      input("saveFolder").value = selected;
    }
  } catch (error) {
    setStatus("No se pudo abrir el selector de carpetas.", "error");
    console.error("[settings] selector de carpeta", error);
  }
}

async function save(): Promise<void> {
  if (draft === null) {
    return;
  }
  const next = readForm(draft);
  const problem = validate(next);
  if (problem !== null) {
    setStatus(problem, "error");
    return;
  }

  setStatus("Guardando…", "");
  try {
    const saved = await saveSettings(next);
    render(saved);
    await refreshPrintScreenWarning();
    setStatus("Ajustes guardados.", "ok");
  } catch (error) {
    setStatus("Error al guardar los ajustes.", "error");
    console.error("[settings] guardar", error);
  }
}

async function reload(): Promise<void> {
  try {
    const settings = await getSettings();
    render(settings);
    await refreshPrintScreenWarning();
    setStatus("Cambios descartados.", "");
  } catch (error) {
    setStatus("Error al recargar los ajustes.", "error");
    console.error("[settings] recargar", error);
  }
}

function wire(): void {
  wireRecorders();

  byId<HTMLButtonElement>("btn-folder").addEventListener("click", () => {
    void pickFolder();
  });
  byId<HTMLButtonElement>("btn-save").addEventListener("click", () => {
    void save();
  });
  byId<HTMLButtonElement>("btn-reload").addEventListener("click", () => {
    void reload();
  });
  byId<HTMLButtonElement>("btn-accent-reset").addEventListener("click", () => {
    input("accentColor").value = FALLBACK_ACCENT;
    previewAccent(FALLBACK_ACCENT);
  });
  byId<HTMLButtonElement>("btn-about").addEventListener("click", () => {
    openAbout().catch((error: unknown) => {
      setStatus("No se pudo abrir «Acerca de».", "error");
      console.error("[settings] acerca de", error);
    });
  });
  input("replacePrintScreen").addEventListener("change", (event) => {
    const target = event.target;
    if (target instanceof HTMLInputElement && !target.checked) {
      renderPrintScreenWarning(null);
    }
  });
  input("accentColor").addEventListener("input", (event) => {
    const target = event.target;
    if (target instanceof HTMLInputElement) {
      previewAccent(target.value);
    }
  });
}

async function init(): Promise<void> {
  byId("brand-mark").innerHTML = LOGO_MARK;
  mountIcons();
  wire();

  try {
    render(await getSettings());
    await refreshPrintScreenWarning();
  } catch (error) {
    setStatus("No se pudieron cargar los ajustes.", "error");
    console.error("[settings] cargar", error);
  }
}

void init();
