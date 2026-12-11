/**
 * Recortes Pro — service worker.
 *
 * Turns extension commands into deep links of the desktop app:
 *   recortes://capture?mode=<region|window|fullscreen|record>
 *
 * Why chrome.tabs.create + delayed remove instead of chrome.tabs.update on a
 * pre-created inactive tab: updating an inactive tab to an external protocol
 * does not reliably hand off to the OS handler, and the tab stays stuck on the
 * "about:blank" page. Creating a foreground tab forces the navigation to run
 * and can then be closed once the protocol handler has taken over.
 */

const PROTOCOL_PREFIX = "recortes://capture?mode=";
const VALID_MODES = new Set(["region", "window", "fullscreen", "record"]);
const TAB_CLEANUP_DELAY_MS = 1500;

/**
 * Maps a manifest command name to a deep-link mode.
 * @param {string} command
 * @returns {"region" | "window" | "fullscreen" | "record" | null}
 */
function modeForCommand(command) {
  switch (command) {
    case "capture-region":
      return "region";
    case "capture-window":
      return "window";
    case "capture-fullscreen":
      return "fullscreen";
    case "toggle-record":
      return "record";
    default:
      return null;
  }
}

/**
 * Closes the helper tab if it still exists. Errors are expected when the
 * protocol hand-off already destroyed it, so they are logged, never rethrown.
 * @param {number} tabId
 * @returns {Promise<void>}
 */
async function closeHelperTab(tabId) {
  try {
    await chrome.tabs.remove(tabId);
  } catch (error) {
    console.warn(`[recortes] helper tab ${tabId} already gone`, error);
  }
}

/**
 * Opens the desktop app with the requested capture mode.
 * @param {string} mode
 * @returns {Promise<void>}
 */
async function launch(mode) {
  if (!VALID_MODES.has(mode)) {
    console.error(`[recortes] unknown capture mode: ${mode}`);
    return;
  }

  const url = `${PROTOCOL_PREFIX}${mode}`;
  /** @type {chrome.tabs.Tab | undefined} */
  let tab;

  try {
    tab = await chrome.tabs.create({ url, active: true });
  } catch (error) {
    console.error(`[recortes] failed to open ${url}`, error);
    return;
  }

  if (!tab || typeof tab.id !== "number") {
    console.error(`[recortes] tab creation returned no id for ${url}`, tab);
    return;
  }

  const tabId = tab.id;
  // The worker may be terminated while the timer is pending; 1.5 s is well
  // inside the idle window, so a plain timer is safe here.
  setTimeout(() => {
    void closeHelperTab(tabId);
  }, TAB_CLEANUP_DELAY_MS);
}

chrome.commands.onCommand.addListener((command) => {
  const mode = modeForCommand(command);
  if (mode === null) {
    console.warn(`[recortes] unhandled command: ${command}`);
    return;
  }
  void launch(mode);
});

chrome.runtime.onInstalled.addListener((details) => {
  if (details.reason === "install") {
    console.info("[recortes] launcher installed");
  }
  // Hotkeys can silently clash with the OS/browser; surface the registry so
  // support requests are easy to diagnose.
  void chrome.commands
    .getAll()
    .then((commands) => {
      for (const command of commands) {
        console.info(
          `[recortes] command ${command.name}: ${command.shortcut ?? "sin atajo"}`,
        );
      }
    })
    .catch((error) => {
      console.error("[recortes] could not read commands", error);
    });
});
