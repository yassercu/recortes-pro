/**
 * First-run wizard (SPEC §12): hotkey, browser launcher and a short cheat sheet.
 * Opened from `actions::open_welcome` on first launch, Settings and the tray.
 */
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

import logoUrl from "./assets/logo-fondo-oscuro.svg?url";
import {
  copyText,
  getSettings,
  installExtension,
  listBrowsers,
  saveSettings,
  setProtocolPolicy,
  welcomeTakeStep,
  type BrowserInfo,
  type Settings,
} from "./lib/api";
import { hotkeyFromEvent, isPlausibleHotkey } from "./lib/hotkey";
import { ICONS, LOGO_MARK, mountIcons } from "./lib/icons";

const LAST_STEP = 3;

let draft: Settings | null = null;
let currentStep = 1;
let recording = false;
let installedPath: string | null = null;
const policyBrowsers = new Set<string>();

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
const browserList = byId<HTMLDivElement>("browser-list");
const browserEmpty = byId<HTMLParagraphElement>("browser-empty");
const browserStatus = byId<HTMLParagraphElement>("browser-status");
const guide = byId<HTMLDivElement>("guide");
const guidePath = byId<HTMLElement>("extension-path");
const policyNote = byId<HTMLParagraphElement>("policy-note");
const copyPathButton = byId<HTMLButtonElement>("btn-copy-path");
const installButton = byId<HTMLButtonElement>("btn-install");
const browserNames = new Map<string, string>();

function errorMessage(error: unknown): string {
  return typeof error === "string" ? error : "Operación no completada.";
}

function setTone(node: HTMLElement, tone: "" | "ok" | "error"): void {
  node.classList.toggle("is-ok", tone === "ok");
  node.classList.toggle("is-error", tone === "error");
}

function setHotkeyStatus(message: string, tone: "" | "ok" | "error" = ""): void {
  hotkeyStatus.textContent = message;
  setTone(hotkeyStatus, tone);
}

function setBrowserStatus(message: string, tone: "" | "ok" | "error" = ""): void {
  browserStatus.textContent = message;
  setTone(browserStatus, tone);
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

/* --- Browser cards ------------------------------------------------------ */

function policyToggle(browser: BrowserInfo): HTMLLabelElement {
  const label = document.createElement("label");
  label.className = "policy-toggle";
  label.title = browser.policySupported
    ? "Escribe la política AutoLaunchProtocolsFromOrigins para el origen de la extensión"
    : "Este navegador no admite políticas y mostrará el aviso del sistema la primera vez";

  const box = document.createElement("input");
  box.type = "checkbox";
  box.disabled = !browser.policySupported;
  box.setAttribute("aria-label", `Evitar el aviso al abrir Recortes Pro desde ${browser.name}`);

  const text = document.createElement("span");
  text.textContent = browser.policySupported ? "Sin aviso" : "Sin políticas";

  if (!browser.policySupported) {
    label.classList.add("is-unsupported");
  }

  box.addEventListener("change", () => {
    void applyPolicy(browser, box);
  });

  label.append(box, text);
  return label;
}

async function applyPolicy(browser: BrowserInfo, box: HTMLInputElement): Promise<void> {
  const enabled = box.checked;
  try {
    await setProtocolPolicy(browser.id, enabled);
    if (enabled) {
      policyBrowsers.add(browser.id);
    } else {
      policyBrowsers.delete(browser.id);
    }
    policyNote.hidden = policyBrowsers.size === 0;
    setBrowserStatus(
      enabled
        ? `Aviso desactivado para ${browser.name} (aparece como «administrado por la organización»).`
        : `Aviso del sistema restaurado para ${browser.name}.`,
      "ok",
    );
  } catch (error) {
    box.checked = !enabled;
    setBrowserStatus(errorMessage(error), "error");
    console.error("[welcome] política del navegador", error);
  }
}

function buildCard(browser: BrowserInfo): HTMLElement {
  const card = document.createElement("article");
  card.className = "browser-card";
  card.setAttribute("role", "listitem");

  const select = document.createElement("input");
  select.type = "checkbox";
  select.className = "browser-select";
  select.checked = true;
  select.dataset["browserId"] = browser.id;
  select.setAttribute("aria-label", `Instalar el lanzador en ${browser.name}`);

  const icon = document.createElement("span");
  icon.className = "browser-icon";
  icon.innerHTML = ICONS.browser;

  const copy = document.createElement("span");
  copy.className = "browser-copy";
  const name = document.createElement("strong");
  name.textContent = browser.name;
  const exe = document.createElement("small");
  exe.textContent = browser.exePath;
  exe.title = browser.exePath;
  copy.append(name, exe);

  const actions = document.createElement("span");
  actions.className = "browser-actions";
  actions.append(policyToggle(browser));

  card.append(select, icon, copy, actions);
  return card;
}

function renderBrowsers(browsers: BrowserInfo[]): void {
  browserList.replaceChildren();
  browserEmpty.hidden = browsers.length > 0;
  browserNames.clear();
  browsers.forEach((browser, index) => {
    browserNames.set(browser.id, browser.name);
    const card = buildCard(browser);
    card.style.animationDelay = `${String(index * 40)}ms`;
    browserList.append(card);
  });
}

async function loadBrowsers(): Promise<void> {
  try {
    renderBrowsers(await listBrowsers());
  } catch (error) {
    browserEmpty.hidden = false;
    setBrowserStatus("No se pudieron detectar los navegadores instalados.", "error");
    console.error("[welcome] listar navegadores", error);
  }
}

function selectedBrowsers(): string[] {
  return Array.from(document.querySelectorAll<HTMLInputElement>("input.browser-select"))
    .filter((box) => box.checked && !box.disabled)
    .map((box) => box.dataset["browserId"] ?? "")
    .filter((id) => id.length > 0);
}

async function installSelected(): Promise<void> {
  const ids = selectedBrowsers();
  if (ids.length === 0) {
    setBrowserStatus("Marca al menos un navegador.", "error");
    return;
  }
  installButton.disabled = true;
  const failures: string[] = [];
  for (const id of ids) {
    const name = browserNames.get(id) ?? id;
    const card = document.querySelector<HTMLElement>(
      `input.browser-select[data-browser-id="${id}"]`,
    )?.closest<HTMLElement>(".browser-card");
    try {
      setBrowserStatus(`Copiando la extensión para ${name}…`);
      const result = await installExtension(id);
      installedPath = result.extensionPath;
      guidePath.textContent = result.extensionPath;
      guide.hidden = false;
      card?.classList.add("is-installed");
    } catch (error) {
      failures.push(`${name}: ${errorMessage(error)}`);
      console.error("[welcome] instalar extensión", id, error);
    }
  }
  installButton.disabled = false;
  if (failures.length > 0) {
    setBrowserStatus(`Algunos navegadores fallaron — ${failures.join("; ")}`, "error");
  } else {
    setBrowserStatus(
      `Listo. Ruta en el portapapeles: ${installedPath ?? "—"}. Activa el modo de desarrollador y carga la extensión.`,
      "ok",
    );
  }
}

async function copyPath(): Promise<void> {
  if (installedPath === null) {
    return;
  }
  try {
    await copyText(installedPath);
    setBrowserStatus("Ruta copiada al portapapeles.", "ok");
  } catch (error) {
    setBrowserStatus("No se pudo copiar la ruta.", "error");
    console.error("[welcome] copiar ruta", error);
  }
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
  copyPathButton.addEventListener("click", () => {
    void copyPath();
  });
  installButton.addEventListener("click", () => {
    void installSelected();
  });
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
    const pending = await welcomeTakeStep();
    if (pending !== null) {
      goTo(pending);
    } else if (settings.firstRunDone) {
      goTo(2);
    }
  } catch (error) {
    setHotkeyStatus("No se pudieron cargar los ajustes.", "error");
    console.error("[welcome] cargar ajustes", error);
  }

  try {
    await listen<number>("welcome-step", (event) => {
      goTo(event.payload);
    });
  } catch (error) {
    console.error("[welcome] escuchar cambio de paso", error);
  }

  void loadBrowsers();
}

void init();
