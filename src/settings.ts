import { open } from "@tauri-apps/plugin-dialog";
import { getVersion } from "@tauri-apps/api/app";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  checkUpdate,
  getPrintScreenWarning,
  getSettings,
  installUpdate,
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
const currentVersion = byId<HTMLElement>("current-version");
const btnCheckUpdate = byId<HTMLButtonElement>("btn-check-update");
const btnInstallUpdate = byId<HTMLButtonElement>("btn-install-update");
const updateStatus = byId<HTMLParagraphElement>("updateStatus");

/** Version offered by the last successful check, or `null` when there is nothing to install. */
let pendingVersion: string | null = null;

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

/* --- Updates ------------------------------------------------------------ */

function setUpdateStatus(message: string, tone: "" | "ok" | "error"): void {
  updateStatus.textContent = message;
  updateStatus.hidden = false;
  updateStatus.classList.toggle("is-ok", tone === "ok");
  updateStatus.classList.toggle("is-error", tone === "error");
}

function clearPendingUpdate(): void {
  pendingVersion = null;
  btnInstallUpdate.hidden = true;
}

/** Always ends with a message: a check that cannot run must not leave the user waiting. */
async function runUpdateCheck(): Promise<void> {
  btnCheckUpdate.disabled = true;
  setUpdateStatus("Comprobando…", "");
  try {
    const result = await checkUpdate();
    if (result.state === "available") {
      pendingVersion = result.data.version;
      btnInstallUpdate.hidden = false;
      btnInstallUpdate.textContent = `Instalar ${result.data.version}`;
      setUpdateStatus(`Nueva versión ${result.data.version} disponible.`, "ok");
      return;
    }
    clearPendingUpdate();
    if (result.state === "upToDate") {
      setUpdateStatus(`Ya tienes la última versión (${result.data.currentVersion}).`, "ok");
      return;
    }
    setUpdateStatus(`No se pudo comprobar: ${result.data.message}`, "error");
  } catch (error) {
    clearPendingUpdate();
    setUpdateStatus(`No se pudo comprobar: ${describe(error)}`, "error");
    console.error("[settings] comprobar actualizaciones", error);
  } finally {
    btnCheckUpdate.disabled = false;
  }
}

async function runUpdateInstall(): Promise<void> {
  if (pendingVersion === null) {
    return;
  }
  btnCheckUpdate.disabled = true;
  btnInstallUpdate.disabled = true;
  setUpdateStatus("Descargando…", "");
  try {
    await installUpdate((event) => {
      if (event.event === "started") {
        const total = event.data.contentLength;
        setUpdateStatus(
          total === null ? "Descargando…" : `Descargando ${(total / 1048576).toFixed(1)} MiB…`,
          "",
        );
      } else if (event.event === "finished") {
        setUpdateStatus("Instalación iniciada. La app se cerrará para instalar.", "ok");
      }
    });
  } catch (error) {
    setUpdateStatus(`No se pudo instalar: ${describe(error)}`, "error");
    btnCheckUpdate.disabled = false;
    btnInstallUpdate.disabled = false;
  }
}

function describe(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

async function initUpdates(): Promise<void> {
  btnCheckUpdate.addEventListener("click", () => {
    void runUpdateCheck();
  });
  btnInstallUpdate.addEventListener("click", () => {
    void runUpdateInstall();
  });
  try {
    currentVersion.textContent = await getVersion();
  } catch (error) {
    console.error("[settings] versión actual", error);
  }
  // Opening Settings always shows a fresh check result, so the user never has to guess.
  void runUpdateCheck();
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

/** Confirmation beat, then the fade that runs before the window closes. */
const SAVE_FEEDBACK_MS = 460;
const SAVE_FADE_MS = 160;

let saving = false;

async function closeSettings(): Promise<void> {
  try {
    await getCurrentWindow().close();
  } catch (error) {
    console.error("[settings] cerrar", error);
    document.body.classList.remove("is-closing");
    saving = false;
    byId<HTMLButtonElement>("btn-save").disabled = false;
  }
}

/** Plays the saved pulse and closes the window; reduced motion skips straight to closing. */
function confirmSavedAndClose(): void {
  document.body.classList.add("is-saved");
  if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    void closeSettings();
    return;
  }
  window.setTimeout(() => {
    document.body.classList.add("is-closing");
    window.setTimeout(() => {
      void closeSettings();
    }, SAVE_FADE_MS);
  }, SAVE_FEEDBACK_MS);
}

async function save(): Promise<void> {
  if (draft === null || saving) {
    return;
  }
  const next = readForm(draft);
  const problem = validate(next);
  if (problem !== null) {
    setStatus(problem, "error");
    return;
  }

  saving = true;
  const saveButton = byId<HTMLButtonElement>("btn-save");
  saveButton.disabled = true;
  setStatus("Guardando…", "");
  try {
    const saved = await saveSettings(next);
    render(saved);
    await refreshPrintScreenWarning();
    setStatus("Ajustes guardados.", "ok");
    confirmSavedAndClose();
  } catch (error) {
    saving = false;
    saveButton.disabled = false;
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
  void initUpdates();

  try {
    render(await getSettings());
    await refreshPrintScreenWarning();
  } catch (error) {
    setStatus("No se pudieron cargar los ajustes.", "error");
    console.error("[settings] cargar", error);
  }
}

void init();
