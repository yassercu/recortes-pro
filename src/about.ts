/**
 * "Acerca de guiño" dialog: identity and the version read at runtime.
 * Makes no network calls; the window closes with the button or Escape.
 */
import { getVersion } from "@tauri-apps/api/app";
import { getCurrentWindow } from "@tauri-apps/api/window";

import logoUrl from "./assets/logo-fondo-oscuro.svg?url";
import { formatVersionLine } from "./lib/about-info";

function byId<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (node === null) {
    throw new Error(`Elemento #${id} no encontrado en about.html`);
  }
  return node as T;
}

async function loadVersion(): Promise<void> {
  const versionNode = byId<HTMLParagraphElement>("about-version");
  try {
    versionNode.textContent = formatVersionLine(await getVersion());
  } catch (error) {
    versionNode.textContent = "Versión no disponible";
    console.error("[about] leer la versión", error);
  }
}

async function closeWindow(): Promise<void> {
  try {
    await getCurrentWindow().close();
  } catch (error) {
    console.error("[about] cerrar ventana", error);
  }
}

function wire(): void {
  byId<HTMLButtonElement>("btn-close").addEventListener("click", () => {
    void closeWindow();
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      void closeWindow();
    }
  });
}

function init(): void {
  byId<HTMLImageElement>("about-logo").src = logoUrl;
  wire();
  void loadVersion();
}

init();
