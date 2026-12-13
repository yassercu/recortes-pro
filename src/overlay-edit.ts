/**
 * Pure geometry for the quick-edit tools of the capture overlay.
 *
 * Kept apart from `overlay.ts` because that module owns DOM state and cannot be imported
 * by the tests. Every rect here is in physical pixels of the frozen frame.
 */
import type { Rect, RedactMode } from "./editor/model";

/**
 * Tools the overlay can drag out without opening the editor.
 * `blur` is the editor's soft blur (fixed small radius); strong censoring is `redact` in blur mode.
 */
export type QuickTool = "redact" | "arrow" | "rectangle" | "blur";

export const QUICK_TOOLS: readonly QuickTool[] = ["redact", "arrow", "rectangle", "blur"];

export function isQuickTool(value: string): value is QuickTool {
  return (QUICK_TOOLS as readonly string[]).includes(value);
}

/** Censor effects offered by the overlay and the editor, in menu order. */
export const REDACT_MODES: readonly RedactMode[] = ["solid", "blur", "pixelate"];

const REDACT_LABELS: Readonly<Record<RedactMode, string>> = {
  solid: "bloque sólido",
  blur: "Desenfocar",
  pixelate: "pixelar",
};

/** Accepts a `data-censor` value from the menus. */
export function isRedactMode(value: string): value is RedactMode {
  return (REDACT_MODES as readonly string[]).includes(value);
}

/** Effect name used in the «Censurar: …» button title. */
export function redactModeLabel(mode: RedactMode): string {
  return REDACT_LABELS[mode];
}

/** A fresh sticker spans 35 % of the selection width and 18 % of its height. */
export const STICKER_WIDTH_RATIO = 0.35;
export const STICKER_HEIGHT_RATIO = 0.18;

/** Box for a sticker inserted from the overlay palette, centred in the selection. */
export function stickerRect(selection: Rect): Rect {
  const width = Math.max(1, Math.round(selection.width * STICKER_WIDTH_RATIO));
  const height = Math.max(1, Math.round(selection.height * STICKER_HEIGHT_RATIO));
  return {
    x: Math.round(selection.x + (selection.width - width) / 2),
    y: Math.round(selection.y + (selection.height - height) / 2),
    width,
    height,
  };
}
