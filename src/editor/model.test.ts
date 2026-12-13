import { describe, expect, it } from "vitest";
import {
  EMPTY_STATE,
  createDragShape,
  createStepShape,
  createStickerShape,
  createTextShape,
  findShape,
  handleAt,
  hitTestShape,
  intersectRect,
  normalizeRect,
  redactBlurRadius,
  redactDownscale,
  resizeBounds,
  scaleShape,
  shapeAt,
  shapeBounds,
  translateShape,
  withShape,
  withoutShape,
  type Point,
  type RectangleShape,
  type StyleSnapshot,
} from "./model";

const STYLE: StyleSnapshot = { color: "#C9F458", strokeWidth: 4 };

function rectangle(x: number, y: number, width: number, height: number): RectangleShape {
  return createDragShape("rectangle", { x, y }, { x: x + width, y: y + height }, STYLE) as RectangleShape;
}

describe("geometry", () => {
  it("normalizes inverted drags", () => {
    const rect = normalizeRect({ x: 120, y: 80 }, { x: 20, y: 10 });
    expect(rect).toEqual({ x: 20, y: 10, width: 100, height: 70 });
  });

  it("intersects rects and rejects disjoint ones", () => {
    expect(intersectRect({ x: 0, y: 0, width: 10, height: 10 }, { x: 5, y: 5, width: 10, height: 10 })).toEqual({
      x: 5,
      y: 5,
      width: 5,
      height: 5,
    });
    expect(intersectRect({ x: 0, y: 0, width: 4, height: 4 }, { x: 9, y: 9, width: 4, height: 4 })).toBeNull();
  });

  it("resizes a box from any handle without collapsing it", () => {
    const bounds = { x: 10, y: 10, width: 100, height: 60 };
    expect(resizeBounds(bounds, "se", { x: 200, y: 200 })).toEqual({ x: 10, y: 10, width: 190, height: 190 });
    expect(resizeBounds(bounds, "nw", { x: 500, y: 500 })).toEqual({ x: 108, y: 68, width: 2, height: 2 });
    expect(resizeBounds(bounds, "e", { x: 40, y: 0 })).toEqual({ x: 10, y: 10, width: 30, height: 60 });
  });
});

describe("shapes", () => {
  it("builds a box shape with the requested style", () => {
    const shape = rectangle(10, 20, 30, 40);
    expect(shape.kind).toBe("rectangle");
    expect(shape.rect).toEqual({ x: 10, y: 20, width: 30, height: 40 });
    expect(shape.color).toBe(STYLE.color);
    expect(shape.strokeWidth).toBe(STYLE.strokeWidth);
  });

  it("computes bounds for every shape family", () => {
    expect(shapeBounds(rectangle(10, 20, 30, 40))).toEqual({ x: 8, y: 18, width: 34, height: 44 });

    const text = createTextShape({ x: 5, y: 50 }, STYLE);
    const textBounds = shapeBounds({ ...text, text: "hola" });
    expect(textBounds.x).toBe(5);
    expect(textBounds.width).toBeGreaterThan(0);

    const step = createStepShape({ x: 100, y: 100 }, STYLE, 3);
    expect(shapeBounds(step)).toEqual({
      x: 100 - step.radius - 2,
      y: 100 - step.radius - 2,
      width: (step.radius + 2) * 2,
      height: (step.radius + 2) * 2,
    });
  });

  it("hits lines by distance and boxes by area", () => {
    const line = createDragShape("line", { x: 0, y: 0 }, { x: 100, y: 0 }, STYLE);
    expect(hitTestShape(line, { x: 50, y: 2 })).toBe(true);
    expect(hitTestShape(line, { x: 50, y: 20 })).toBe(false);

    const box = rectangle(0, 0, 100, 100);
    expect(hitTestShape(box, { x: 50, y: 50 })).toBe(true);
    expect(hitTestShape(box, { x: 400, y: 400 })).toBe(false);
  });

  it("returns the topmost shape under the cursor", () => {
    const first = rectangle(0, 0, 100, 100);
    const second = rectangle(20, 20, 100, 100);
    expect(shapeAt([first, second], { x: 50, y: 50 })?.id).toBe(second.id);
    expect(shapeAt([first, second], { x: 5, y: 5 })?.id).toBe(first.id);
    expect(shapeAt([first], { x: 500, y: 500 })).toBeNull();
  });

  it("finds resize handles around a box", () => {
    const bounds = { x: 0, y: 0, width: 100, height: 100 };
    expect(handleAt(bounds, { x: 100, y: 100 })).toBe("se");
    expect(handleAt(bounds, { x: 0, y: 50 })).toBe("w");
    expect(handleAt(bounds, { x: 50, y: 50 })).toBeNull();
  });
});

describe("transformations", () => {
  it("translates without mutating the original", () => {
    const shape = rectangle(10, 10, 20, 20);
    const moved = translateShape(shape, { x: 5, y: -5 });
    expect(moved.kind).toBe("rectangle");
    if (moved.kind === "rectangle") {
      expect(moved.rect).toEqual({ x: 15, y: 5, width: 20, height: 20 });
    }
    expect(shape.rect).toEqual({ x: 10, y: 10, width: 20, height: 20 });
    expect(moved.id).toBe(shape.id);
  });

  it("scales points from one bounding box to another", () => {
    const line = createDragShape("line", { x: 0, y: 0 }, { x: 10, y: 10 }, STYLE);
    const scaled = scaleShape(line, { x: 0, y: 0, width: 10, height: 10 }, { x: 0, y: 0, width: 100, height: 50 });
    expect(scaled.kind).toBe("line");
    if (scaled.kind === "line") {
      expect(scaled.end).toEqual({ x: 100, y: 50 });
    }
  });

  it("scales text size with the resize handle", () => {
    const text = { ...createTextShape({ x: 10, y: 10 }, STYLE), text: "hola" };
    const scaled = scaleShape(text, { x: 0, y: 0, width: 10, height: 10 }, { x: 0, y: 0, width: 10, height: 20 });
    expect(scaled.kind).toBe("text");
    if (scaled.kind === "text") {
      expect(scaled.fontSize).toBeCloseTo(text.fontSize * 2);
    }
  });
});

describe("state", () => {
  it("inserts, replaces and removes by id", () => {
    const shape = rectangle(0, 0, 10, 10);
    const added = withShape(EMPTY_STATE, shape);
    expect(added.shapes).toHaveLength(1);

    const moved = translateShape(shape, { x: 5, y: 5 });
    const replaced = withShape(added, moved);
    expect(replaced.shapes).toHaveLength(1);
    expect(findShape(replaced, shape.id)).toBe(moved);

    const cleared = withoutShape(replaced, shape.id);
    expect(cleared.shapes).toHaveLength(0);
    expect(findShape(cleared, shape.id)).toBeNull();
    expect(findShape(cleared, null)).toBeNull();
  });

  it("numbers steps from the state counter", () => {
    const first = createStepShape({ x: 0, y: 0 }, STYLE, 1);
    const second = createStepShape({ x: 0, y: 0 }, STYLE, 2);
    expect(first.index).toBe(1);
    expect(second.index).toBe(2);
    expect(first.id).not.toBe(second.id);
  });

  it("keeps a point helper honest for text placement", () => {
    const point: Point = { x: 3, y: 4 };
    const text = createTextShape(point, STYLE);
    expect(text.position).toEqual(point);
    expect(text.text).toBe("");
  });
});

describe("redactBlurRadius", () => {
  it("scales with the smaller side of a small selection", () => {
    expect(redactBlurRadius(60, 30)).toBeGreaterThanOrEqual(27);
    expect(redactBlurRadius(30, 60)).toBe(redactBlurRadius(60, 30));
  });

  it("caps a large selection so the pass stays cheap", () => {
    expect(redactBlurRadius(1200, 600)).toBe(240);
    expect(redactBlurRadius(4000, 4000)).toBe(240);
  });

  it("never drops below the 24 px floor", () => {
    expect(redactBlurRadius(1, 1)).toBe(24);
    expect(redactBlurRadius(0, 0)).toBe(24);
    expect(redactBlurRadius(10, 4)).toBe(24);
  });
});

describe("redactDownscale", () => {
  it("keeps a x8 floor so tiny boxes still shrink", () => {
    expect(redactDownscale(1, 1)).toBe(8);
    expect(redactDownscale(30, 30)).toBe(8);
    expect(redactDownscale(0, 0)).toBe(8);
  });

  it("grows with the smaller side", () => {
    expect(redactDownscale(240, 120)).toBe(20);
    expect(redactDownscale(240, 120)).toBeGreaterThan(redactDownscale(60, 30));
  });

  it("is orientation independent and capped for large boxes", () => {
    expect(redactDownscale(60, 240)).toBe(redactDownscale(240, 60));
    expect(redactDownscale(1200, 600)).toBe(32);
    expect(redactDownscale(4000, 4000)).toBe(32);
  });
});

describe("redact and sticker shapes", () => {
  it("creates a censor as an opaque black box", () => {
    const shape = createDragShape("redact", { x: 10, y: 20 }, { x: 40, y: 60 }, STYLE);
    expect(shape.kind).toBe("redact");
    if (shape.kind === "redact") {
      expect(shape.color).toBe("#000000");
      expect(shape.rect).toEqual({ x: 10, y: 20, width: 30, height: 40 });
      expect(shape.strokeWidth).toBe(STYLE.strokeWidth);
      expect(shape.mode).toBe("solid");
    }
  });

  it("uses the censor effect requested by the style", () => {
    const blurred = createDragShape("redact", { x: 0, y: 0 }, { x: 20, y: 20 }, {
      ...STYLE,
      redactMode: "blur",
    });
    expect(blurred.kind).toBe("redact");
    if (blurred.kind === "redact") {
      expect(blurred.mode).toBe("blur");
      expect(blurred.color).toBe("#000000");
    }

    const pixelated = createDragShape("redact", { x: 0, y: 0 }, { x: 20, y: 20 }, {
      ...STYLE,
      redactMode: "pixelate",
    });
    if (pixelated.kind === "redact") {
      expect(pixelated.mode).toBe("pixelate");
    }
  });

  it("bounds and hits a censor by its box, never by a stroke", () => {
    const shape = createDragShape("redact", { x: 10, y: 20 }, { x: 40, y: 60 }, STYLE);
    expect(shapeBounds(shape)).toEqual({ x: 10, y: 20, width: 30, height: 40 });
    expect(hitTestShape(shape, { x: 25, y: 40 })).toBe(true);
    expect(hitTestShape(shape, { x: 10, y: 20 })).toBe(true);
    expect(hitTestShape(shape, { x: 40, y: 60 })).toBe(true);
    expect(hitTestShape(shape, { x: 200, y: 200 })).toBe(false);
  });

  it("translates and scales a censor like the other boxes", () => {
    const shape = createDragShape("redact", { x: 10, y: 10 }, { x: 30, y: 30 }, STYLE);
    const moved = translateShape(shape, { x: -5, y: 7 });
    expect(moved.kind).toBe("redact");
    if (moved.kind === "redact") {
      expect(moved.rect).toEqual({ x: 5, y: 17, width: 20, height: 20 });
    }

    const scaled = scaleShape(
      shape,
      { x: 0, y: 0, width: 10, height: 10 },
      { x: 0, y: 0, width: 20, height: 20 },
    );
    expect(scaled.kind).toBe("redact");
    if (scaled.kind === "redact") {
      expect(scaled.rect).toEqual({ x: 20, y: 20, width: 40, height: 40 });
    }
  });

  it("builds a sticker with a glyph and no source", () => {
    const rect = { x: 100, y: 50, width: 200, height: 100 };
    const shape = createStickerShape(rect, "😀", null, STYLE);
    expect(shape.kind).toBe("sticker");
    expect(shape.rect).toEqual(rect);
    expect(shape.glyph).toBe("😀");
    expect(shape.src).toBeNull();
    expect(shape.color).toBe(STYLE.color);
    expect(shapeBounds(shape)).toEqual(rect);
    expect(hitTestShape(shape, { x: 200, y: 100 })).toBe(true);
    expect(hitTestShape(shape, { x: 900, y: 900 })).toBe(false);
  });

  it("keeps an image sticker on its box when moving and resizing", () => {
    const shape = createStickerShape(
      { x: 10, y: 20, width: 50, height: 25 },
      "",
      "asset://sticker.png",
      STYLE,
    );
    const moved = translateShape(shape, { x: 5, y: -5 });
    expect(moved.kind).toBe("sticker");
    if (moved.kind === "sticker") {
      expect(moved.rect).toEqual({ x: 15, y: 15, width: 50, height: 25 });
      expect(moved.src).toBe("asset://sticker.png");
    }

    const scaled = scaleShape(
      shape,
      { x: 0, y: 0, width: 50, height: 25 },
      { x: 0, y: 0, width: 100, height: 50 },
    );
    expect(scaled.kind).toBe("sticker");
    if (scaled.kind === "sticker") {
      expect(scaled.rect).toEqual({ x: 20, y: 40, width: 100, height: 50 });
    }
  });
});