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
  | "check";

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
