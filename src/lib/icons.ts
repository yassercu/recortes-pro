/** Hand-written lucide-style icons (no icon CDN, no runtime fetches). */

export type IconName =
  | "region"
  | "window"
  | "fullscreen"
  | "record"
  | "chevron"
  | "clock"
  | "settings"
  | "close"
  | "folder"
  | "keyboard"
  | "check"
  | "copy"
  | "save"
  | "edit"
  | "pin"
  | "ocr"
  | "cursor"
  | "arrow"
  | "square"
  | "circle"
  | "line"
  | "pen"
  | "highlighter"
  | "text"
  | "step"
  | "pixelate"
  | "blur"
  | "crop"
  | "censor"
  | "sticker"
  | "undo"
  | "redo"
  | "fit"
  | "play"
  | "pause"
  | "stop"
  | "volume"
  | "mic"
  | "browser";

const wrap = (body: string): string =>
  `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${body}</svg>`;

export const ICONS: Record<IconName, string> = {
  region: wrap('<path d="M6 2v14a2 2 0 0 0 2 2h14"/><path d="M18 22V8a2 2 0 0 0-2-2H2"/>'),
  window: wrap('<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18"/><path d="M6.5 6.6h.01"/><path d="M9.5 6.6h.01"/>'),
  fullscreen: wrap(
    '<path d="M8 3H5a2 2 0 0 0-2 2v3"/><path d="M16 3h3a2 2 0 0 1 2 2v3"/><path d="M8 21H5a2 2 0 0 1-2-2v-3"/><path d="M16 21h3a2 2 0 0 0 2-2v-3"/>',
  ),
  record: wrap('<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="3.6" fill="currentColor" stroke="none"/>'),
  chevron: wrap('<path d="m6 9 6 6 6-6"/>'),
  clock: wrap('<circle cx="12" cy="12" r="9"/><path d="M12 7.5V12l3 1.8"/>'),
  settings: wrap(
    '<path d="M4 7h9"/><path d="M17 7h3"/><path d="M4 17h3"/><path d="M11 17h9"/><circle cx="15" cy="7" r="2.2"/><circle cx="9" cy="17" r="2.2"/>',
  ),
  close: wrap('<path d="M18 6 6 18"/><path d="m6 6 12 12"/>'),
  folder: wrap('<path d="M3 7.5A2.5 2.5 0 0 1 5.5 5H9l2 2.5h7.5A2.5 2.5 0 0 1 21 10v7a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17z"/>'),
  keyboard: wrap('<rect x="2.5" y="6" width="19" height="12" rx="2.5"/><path d="M6.5 10h.01"/><path d="M10 10h.01"/><path d="M13.5 10h.01"/><path d="M17 10h.01"/><path d="M8 14h8"/>'),
  check: wrap('<path d="m5 12.5 4.5 4.5L19 7.5"/>'),
  copy: wrap(
    '<rect x="9" y="9" width="12" height="12" rx="2.5"/><path d="M15 5.5A2.5 2.5 0 0 0 12.5 3H5.5A2.5 2.5 0 0 0 3 5.5v7A2.5 2.5 0 0 0 5.5 15"/>',
  ),
  save: wrap(
    '<path d="M5 3h10l4 4v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/><path d="M7 3v5h7"/><rect x="7" y="13" width="10" height="7" rx="1.5"/>',
  ),
  edit: wrap('<path d="M4 20h4l10-10a2.8 2.8 0 0 0-4-4L4 16z"/><path d="m14.5 5.5 4 4"/>'),
  pin: wrap('<path d="M9 3h6l-1 5 3.5 3.5H5.5L9 8z"/><path d="M12 11.5V21"/>'),
  ocr: wrap(
    '<path d="M4 8V6a2 2 0 0 1 2-2h2"/><path d="M16 4h2a2 2 0 0 1 2 2v2"/><path d="M20 16v2a2 2 0 0 1-2 2h-2"/><path d="M8 20H6a2 2 0 0 1-2-2v-2"/><path d="M8 12h8"/>',
  ),
  cursor: wrap('<path d="m5 3 14 7.5-6.2 1.9L9.9 19z"/>'),
  arrow: wrap('<path d="M4 20 20 4"/><path d="M12.5 4H20v7.5"/>'),
  square: wrap('<rect x="4" y="4" width="16" height="16" rx="2.5"/>'),
  circle: wrap('<circle cx="12" cy="12" r="8.5"/>'),
  line: wrap('<path d="M4.5 19.5 19.5 4.5"/>'),
  pen: wrap('<path d="M4 20h4L20 8a2.8 2.8 0 0 0-4-4L4 16z"/>'),
  highlighter: wrap('<path d="m9 14-4 4v3h5l3-3"/><path d="M13 4.5 19.5 11 13 17.5 6.5 11z"/>'),
  text: wrap('<path d="M5 6V4.5h14V6"/><path d="M12 4.5V20"/><path d="M9 20h6"/>'),
  step: wrap('<circle cx="12" cy="12" r="8.5"/><path d="M11 9.5h1.4V15"/><path d="M10.4 15h3.2"/>'),
  pixelate: wrap(
    '<rect x="3.5" y="3.5" width="7" height="7"/><rect x="13.5" y="3.5" width="7" height="7"/><rect x="3.5" y="13.5" width="7" height="7"/><rect x="13.5" y="13.5" width="7" height="7"/>',
  ),
  blur: wrap('<circle cx="12" cy="12" r="8.5" stroke-dasharray="2 3"/><circle cx="12" cy="12" r="4"/>'),
  crop: wrap('<path d="M7 3v14h14"/><path d="M3 7h14v14"/>'),
  censor: wrap(
    '<rect x="3" y="5" width="18" height="14" rx="2.5"/><rect x="7" y="9" width="10" height="6" rx="1.2" fill="currentColor" stroke="none"/>',
  ),
  sticker: wrap(
    '<circle cx="12" cy="12" r="8.5"/><path d="M9 9.8h.01"/><path d="M15 9.8h.01"/><path d="M8.6 14.2a4.6 4.6 0 0 0 6.8 0"/>',
  ),
  undo: wrap('<path d="M4 9h10a5 5 0 0 1 0 10H8"/><path d="m8 5-4 4 4 4"/>'),
  redo: wrap('<path d="M20 9H10a5 5 0 0 0 0 10h6"/><path d="m16 5 4 4-4 4"/>'),
  fit: wrap('<path d="M4 9V4h5"/><path d="M20 9V4h-5"/><path d="M4 15v5h5"/><path d="M20 15v5h-5"/>'),
  play: wrap('<path d="M8 5.5v13l11-6.5z" fill="currentColor" stroke="none"/>'),
  pause: wrap('<rect x="7" y="5" width="3.6" height="14" rx="1" fill="currentColor" stroke="none"/><rect x="13.4" y="5" width="3.6" height="14" rx="1" fill="currentColor" stroke="none"/>'),
  stop: wrap('<rect x="6" y="6" width="12" height="12" rx="2" fill="currentColor" stroke="none"/>'),
  volume: wrap('<path d="M4 9.5h3L12 5v14l-5-4.5H4z"/><path d="M16 9a4.5 4.5 0 0 1 0 6"/><path d="M18.5 6.5a8 8 0 0 1 0 11"/>'),
  mic: wrap('<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0"/><path d="M12 17.5V21"/>'),
  browser: wrap(
    '<circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><path d="M12 3a15 15 0 0 1 0 18"/><path d="M12 3a15 15 0 0 0 0 18"/>',
  ),
};

/** Brand mark extracted from `assets/brand/icono.svg`, accent-aware. */
export const LOGO_MARK = `<svg viewBox="0 0 256 256" aria-hidden="true" focusable="false">
  <rect x="8" y="8" width="240" height="240" rx="76" fill="var(--brand-accent)"/>
  <rect x="46" y="96" width="64" height="64" rx="19" fill="var(--brand-dark)"/>
  <path d="M146 142Q172 100 198 142" fill="none" stroke="var(--brand-dark)" stroke-width="26" stroke-linecap="round" stroke-linejoin="round"/>
</svg>`;

/** Replaces every `[data-icon]` placeholder in the document with its SVG. */
export function mountIcons(root: ParentNode = document): void {
  root.querySelectorAll<HTMLElement>("[data-icon]").forEach((node) => {
    const name = node.dataset["icon"];
    if (name === undefined || !Object.hasOwn(ICONS, name)) {
      return;
    }
    const svg = ICONS[name as IconName];
    if (svg !== undefined) {
      node.innerHTML = svg;
    }
  });
}
