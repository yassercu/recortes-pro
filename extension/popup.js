/**
 * Recortes Pro — popup logic.
 *
 * Navigation to recortes:// from an extension popup is allowed because it
 * happens inside a user gesture; location.href is the most reliable hand-off
 * (chrome.tabs.* is not exposed to popups as a navigation target here).
 */

const PROTOCOL_PREFIX = "recortes://capture?mode=";
const VALID_MODES = new Set(["region", "window", "fullscreen", "record"]);
const CLOSE_DELAY_MS = 250;
const SHORTCUTS_URL = "chrome://extensions/shortcuts";

/**
 * Opens the desktop app with the requested mode and dismisses the popup.
 * @param {string} mode
 * @returns {void}
 */
function launch(mode) {
  if (!VALID_MODES.has(mode)) {
    console.error(`[recortes] unknown capture mode: ${mode}`);
    return;
  }

  location.href = `${PROTOCOL_PREFIX}${mode}`;
  window.setTimeout(() => {
    window.close();
  }, CLOSE_DELAY_MS);
}

for (const anchor of document.querySelectorAll(".action[data-mode]")) {
  anchor.addEventListener("click", (event) => {
    event.preventDefault();
    const mode = anchor.getAttribute("data-mode");
    if (mode === null) {
      console.error("[recortes] action without data-mode", anchor);
      return;
    }
    launch(mode);
  });
}

const shortcutsLink = document.getElementById("open-shortcuts");
if (shortcutsLink !== null) {
  shortcutsLink.addEventListener("click", (event) => {
    event.preventDefault();
    chrome.tabs
      .create({ url: SHORTCUTS_URL, active: true })
      .then(() => {
        window.close();
      })
      .catch((error) => {
        console.error(`[recortes] could not open ${SHORTCUTS_URL}`, error);
      });
  });
} else {
  console.error("[recortes] #open-shortcuts link missing from popup");
}
