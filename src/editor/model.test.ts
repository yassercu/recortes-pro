import { describe, expect, it } from "vitest";
import {
  EMPTY_STATE,
  createDragShape,
  createStepShape,
  createTextShape,
  findShape,
  handleAt,
  hitTestShape,
  intersectRect,
  normalizeRect,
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
