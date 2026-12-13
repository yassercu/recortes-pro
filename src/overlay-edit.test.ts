import { describe, expect, it } from "vitest";
import {
  QUICK_TOOLS,
  REDACT_MODES,
  STICKER_HEIGHT_RATIO,
  STICKER_WIDTH_RATIO,
  isQuickTool,
  isRedactMode,
  redactModeLabel,
  stickerRect,
} from "./overlay-edit";

describe("overlay quick tools", () => {
  it("only accepts the drag tools the overlay can create", () => {
    for (const tool of QUICK_TOOLS) {
      expect(isQuickTool(tool)).toBe(true);
    }
    expect(QUICK_TOOLS).toEqual(["redact", "arrow", "rectangle", "blur"]);
    expect(isQuickTool("blur")).toBe(true);
    for (const tool of ["select", "sticker", "pixelate", "", "redact "]) {
      expect(isQuickTool(tool)).toBe(false);
    }
  });
});

describe("censor effects", () => {
  it("accepts only the three menu values", () => {
    for (const mode of REDACT_MODES) {
      expect(isRedactMode(mode)).toBe(true);
    }
    for (const value of ["black", "", "solid ", "Blur"]) {
      expect(isRedactMode(value)).toBe(false);
    }
  });

  it("names every effect for the «Censurar: …» title", () => {
    expect(REDACT_MODES.map(redactModeLabel)).toEqual([
      "bloque sólido",
      "Desenfocar",
      "pixelar",
    ]);
  });
});

describe("stickerRect", () => {
  it("scales to the selection instead of the whole frame", () => {
    const rect = stickerRect({ x: 100, y: 50, width: 1000, height: 600 });
    expect(rect.width).toBe(Math.round(1000 * STICKER_WIDTH_RATIO));
    expect(rect.height).toBe(Math.round(600 * STICKER_HEIGHT_RATIO));
  });

  it("centres the sticker in the selection", () => {
    const selection = { x: 100, y: 50, width: 1000, height: 600 };
    const rect = stickerRect(selection);
    expect(rect.x + rect.width / 2).toBeCloseTo(selection.x + selection.width / 2, 0);
    expect(rect.y + rect.height / 2).toBeCloseTo(selection.y + selection.height / 2, 0);
  });

  it("keeps the sticker inside the selection", () => {
    const selection = { x: 41, y: -7, width: 13, height: 9 };
    const rect = stickerRect(selection);
    expect(rect.x).toBeGreaterThanOrEqual(selection.x);
    expect(rect.y).toBeGreaterThanOrEqual(selection.y);
    expect(rect.x + rect.width).toBeLessThanOrEqual(selection.x + selection.width + 1);
    expect(rect.y + rect.height).toBeLessThanOrEqual(selection.y + selection.height + 1);
    expect(rect.width).toBeGreaterThanOrEqual(1);
    expect(rect.height).toBeGreaterThanOrEqual(1);
  });
});
