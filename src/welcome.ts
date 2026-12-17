/**
 * First-run wizard (SPEC §12): global hotkey and a short cheat sheet.
 * Opened from `actions::open_welcome` on first launch.
 */
import { getCurrentWindow } from "@tauri-apps/api/window";

import logoUrl from "./assets/logo-fondo-oscuro.svg?url";
import { getSettings, saveSettings, type Settings } from "./lib/api";
import { hotkeyFromEvent, isPlausibleHotkey } from "./lib/hotkey";
import { LOGO_MARK, mountIcons } from "./lib/icons";

const LAST_STEP = 2;

let draft: Settings | null = null;
let currentStep = 1;
let recording = false;

function byId<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (node === null) {
    throw new Error(`Elemento #${id} no encontrado en welcome.html`);
  }
  return node as T;
}

const sections = (): HTMLElement[] =>
  Array.from(document.querySelectorAll<HTMLElement>(".step"));
const dots = (): HTMLElement[] => Array.from(document.querySelectorAll<HTMLElement>(".dot"));

const stepLabel = byId<HTMLSpanElement>("step-label");
const nextButton = byId<HTMLButtonElement>("btn-next");
const backButton = byId<HTMLButtonElement>("btn-back");
const hotkeyButton = byId<HTMLButtonElement>("hotkey-toolbar");
const hotkeyStatus = byId<HTMLParagraphElement>("hotkey-status");

function setTone(node: HTMLElement, tone: "" | "ok" | "error"): void {
  node.classList.toggle("is-ok", tone === "ok");
  node.classList.toggle("is-error", tone === "error");
}

function setHotkeyStatus(message: string, tone: "" | "ok" | "error" = ""): void {
  hotkeyStatus.textContent = message;
  setTone(hotkeyStatus, tone);
}

/* --- Navigation --------------------------------------------------------- */

function setNextLabel(label: string): void {
  nextButton.textContent = label;
  const icon = document.createElement("span");
  icon.className = "icon";
  icon.dataset["icon"] = "chevron";
  nextButton.append(icon);
  mountIcons(nextButton);
}

function goTo(step: number): void {
  currentStep = Math.min(LAST_STEP, Math.max(1, Math.trunc(step)));
  for (const section of sections()) {
    section.classList.toggle("is-active", section.dataset["step"] === String(currentStep));
  }
  dots().forEach((dot, index) => {
    dot.classList.toggle("is-active", index === currentStep - 1);
  });
  stepLabel.textContent = `Paso ${currentStep} de ${LAST_STEP}`;
  backButton.hidden = currentStep === 1;
  setNextLabel(currentStep === LAST_STEP ? "Finalizar" : "Siguiente");
}

/* --- Hotkey recorder ---------------------------------------------------- */

function renderHotkey(value: string): void {
  hotkeyButton.textContent = value.length > 0 ? value : "Sin asignar";
}

function startRecording(): void {
  recording = true;
  hotkeyButton.classList.add("is-recording");
  hotkeyButton.textContent = "Pulsa una combinación…";
  setHotkeyStatus("Esc cancela. Debe incluir Ctrl, Alt, Shift o Win.");
}

function stopRecording(): void {
  recording = false;
  hotkeyButton.classList.remove("is-recording");
  renderHotkey(draft?.hotkeyShowToolbar ?? "");
}

function onKeydown(event: KeyboardEvent): void {
  if (!recording) {
    return;
  }
  event.preventDefault();
  event.stopPropagation();

  if (event.key === "Escape") {
    stopRecording();
    setHotkeyStatus("Cambio cancelado.");
    return;
  }

  const combo = hotkeyFromEvent(event);
  if (combo === null) {
    return;
  }
  if (draft !== null) {
    draft.hotkeyShowToolbar = combo;
  }
  hotkeyButton.textContent = combo;
  recording = false;
  hotkeyButton.classList.remove("is-recording");
  setHotkeyStatus("Atajo listo. Se aplicará al finalizar.");
}

/* --- Finishing ---------------------------------------------------------- */

async function finish(): Promise<void> {
  if (draft === null) {
    await closeWindow();
    return;
  }
  if (!isPlausibleHotkey(draft.hotkeyShowToolbar)) {
    setHotkeyStatus("El atajo necesita un modificador y una tecla (por ejemplo Ctrl+Alt+S).", "error");
    goTo(1);
    return;
  }
  try {
    await saveSettings({ ...draft, firstRunDone: true });
  } catch (error) {
    setHotkeyStatus("No se pudieron guardar los ajustes.", "error");
    console.error("[welcome] guardar ajustes", error);
    return;
  }
  await closeWindow();
}

async function skip(): Promise<void> {
  if (draft !== null) {
    try {
      await saveSettings({ ...draft, firstRunDone: true });
    } catch (error) {
      console.error("[welcome] omitir asistente", error);
    }
  }
  await closeWindow();
}

async function closeWindow(): Promise<void> {
  try {
    await getCurrentWindow().close();
  } catch (error) {
    console.error("[welcome] cerrar ventana", error);
  }
}

/* --- Wiring ------------------------------------------------------------- */

function next(): void {
  if (currentStep === LAST_STEP) {
    void finish();
    return;
  }
  if (currentStep === 1 && draft !== null && !isPlausibleHotkey(draft.hotkeyShowToolbar)) {
    setHotkeyStatus("Elige un atajo válido antes de continuar.", "error");
    return;
  }
  goTo(currentStep + 1);
}

function wire(): void {
  hotkeyButton.addEventListener("click", startRecording);
  document.addEventListener("keydown", onKeydown, { capture: true });

  byId<HTMLButtonElement>("btn-close").addEventListener("click", () => {
    void closeWindow();
  });
  byId<HTMLButtonElement>("btn-skip").addEventListener("click", () => {
    void skip();
  });
  backButton.addEventListener("click", () => {
    goTo(currentStep - 1);
  });
  nextButton.addEventListener("click", next);
}

async function init(): Promise<void> {
  byId("brand-mark").innerHTML = LOGO_MARK;
  const logo = byId<HTMLImageElement>("wizard-logo");
  logo.src = logoUrl;
  mountIcons();
  wire();
  goTo(1);

  try {
    const settings = await getSettings();
    draft = settings;
    renderHotkey(settings.hotkeyShowToolbar);
  } catch (error) {
    setHotkeyStatus("No se pudieron cargar los ajustes.", "error");
    console.error("[welcome] cargar ajustes", error);
  }
}

void init();
