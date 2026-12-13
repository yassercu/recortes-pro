/**
 * Vector object model of the annotation editor.
 *
 * Everything here is pure: shapes are immutable discriminated unions addressed by id, so
 * undo/redo only has to snapshot `EditorState` and the renderer can redraw from scratch.
 * All coordinates are image pixels (the view transform lives in `render.ts`).
 */

export interface Point {
  readonly x: number;
  readonly y: number;
}

export interface Rect {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

export type ToolName =
  | "select"
  | "arrow"
  | "rectangle"
  | "ellipse"
  | "line"
  | "pen"
  | "highlighter"
  | "text"
  | "step"
  | "pixelate"
  | "blur"
  | "redact"
  | "crop";

/** Every paintable shape; stickers are created from the palette, not from a tool. */
export type ShapeKind = Exclude<ToolName, "select" | "crop"> | "sticker";

interface ShapeBase {
  readonly id: string;
  readonly color: string;
  readonly strokeWidth: number;
}

export interface ArrowShape extends ShapeBase {
  readonly kind: "arrow";
  readonly start: Point;
  readonly end: Point;
}

export interface LineShape extends ShapeBase {
  readonly kind: "line";
  readonly start: Point;
  readonly end: Point;
}

export interface RectangleShape extends ShapeBase {
  readonly kind: "rectangle";
  readonly rect: Rect;
}

export interface EllipseShape extends ShapeBase {
  readonly kind: "ellipse";
  readonly rect: Rect;
}

export interface PenShape extends ShapeBase {
  readonly kind: "pen";
  readonly points: readonly Point[];
}

export interface HighlighterShape extends ShapeBase {
  readonly kind: "highlighter";
  readonly points: readonly Point[];
}

export interface TextShape extends ShapeBase {
  readonly kind: "text";
  readonly position: Point;
  readonly text: string;
  readonly fontSize: number;
}

export interface StepShape extends ShapeBase {
  readonly kind: "step";
  readonly center: Point;
  readonly radius: number;
  readonly index: number;
}

export interface PixelateShape extends ShapeBase {
  readonly kind: "pixelate";
  readonly rect: Rect;
  readonly block: number;
}

export interface BlurShape extends ShapeBase {
  readonly kind: "blur";
  readonly rect: Rect;
  readonly radius: number;
}

/**
 * How a censor hides its area: an opaque black block, a heavy blur or a coarse pixelation.
 * A see-through shade is deliberately absent: it leaves the text underneath readable.
 */
export type RedactMode = "solid" | "blur" | "pixelate";

/** Block that hides whatever is underneath (censor); `mode` picks how it hides it. */
export interface RedactShape extends ShapeBase {
  readonly kind: "redact";
  readonly rect: Rect;
  readonly mode: RedactMode;
}

/** Emoji or image placed over the capture; `src` wins over `glyph` when present. */
export interface StickerShape extends ShapeBase {
  readonly kind: "sticker";
  readonly rect: Rect;
  readonly glyph: string;
  readonly src: string | null;
}

export type Shape =
  | ArrowShape
  | LineShape
  | RectangleShape
  | EllipseShape
  | PenShape
  | HighlighterShape
  | TextShape
  | StepShape
  | PixelateShape
  | BlurShape
  | RedactShape
  | StickerShape;

/** Shape kinds that are dragged out from corner to corner. */
export type BoxKind = "rectangle" | "ellipse" | "pixelate" | "blur" | "redact";

/** Everything undo/redo has to restore. */
export interface EditorState {
  readonly shapes: readonly Shape[];
  readonly nextStep: number;
}

export const EMPTY_STATE: EditorState = { shapes: [], nextStep: 1 };

export const MIN_SHAPE_SIZE = 2;
const HANDLE_HIT_RADIUS = 7;
const DEFAULT_BLOCK = 12;
const DEFAULT_BLUR_RADIUS = 12;
/** Censor blocks are always fully opaque black, whatever colour the toolbar has. */
export const REDACT_COLOR = "#000000";

export type Handle = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";

export const HANDLES: readonly Handle[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];

let counter = 0;

/** Short unique id for a new shape (per page load). */
export function nextShapeId(): string {
  counter += 1;
  return `s${counter.toString(36)}`;
}

export function normalizeRect(a: Point, b: Point): Rect {
  return {
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    width: Math.abs(b.x - a.x),
    height: Math.abs(b.y - a.y),
  };
}

export function rectRight(rect: Rect): number {
  return rect.x + rect.width;
}

export function rectBottom(rect: Rect): number {
  return rect.y + rect.height;
}

export function pointInRect(point: Point, rect: Rect): boolean {
  return (
    point.x >= rect.x &&
    point.x <= rect.x + rect.width &&
    point.y >= rect.y &&
    point.y <= rect.y + rect.height
  );
}

export function intersectRect(a: Rect, b: Rect): Rect | null {
  const x = Math.max(a.x, b.x);
  const y = Math.max(a.y, b.y);
  const right = Math.min(rectRight(a), rectRight(b));
  const bottom = Math.min(rectBottom(a), rectBottom(b));
  if (right <= x || bottom <= y) {
    return null;
  }
  return { x, y, width: right - x, height: bottom - y };
}

export function inflateRect(rect: Rect, amount: number): Rect {
  return {
    x: rect.x - amount,
    y: rect.y - amount,
    width: rect.width + amount * 2,
    height: rect.height + amount * 2,
  };
}

export function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

/**
 * Blur radius, in image pixels, for a censor blur of the given rect.
 *
 * A fixed radius that reads well on a full capture still leaves small text legible, so the
 * radius follows the rect's smaller side: a 60×30 box gets 27 px while a whole frame stops
 * at 240 px. The 24 px floor keeps even a tiny selection unreadable.
 */
export function redactBlurRadius(width: number, height: number): number {
  const side = Math.min(Math.abs(width), Math.abs(height));
  return Math.min(240, Math.max(24, side * 0.9));
}

/**
 * Downscale factor, in image pixels, for the censor defocus of the given rect.
 *
 * One pool pixel must span several source pixels so no glyph stroke or facial feature can
 * survive: the 6 px quantum is a quarter of the 24 px floor of {@link redactBlurRadius},
 * which hides a 14 px text line and the eyes, mouth and shading of a face. The x8 floor
 * keeps tiny boxes from skipping the pyramid, and the x32 cap keeps a full-frame box cheap.
 */
export function redactDownscale(width: number, height: number): number {
  const side = Math.max(1, Math.min(Math.abs(width), Math.abs(height)));
  const quantum = redactBlurRadius(1, 1) / 4;
  return Math.min(32, Math.max(8, Math.round(side / quantum)));
}

/** Distance from `point` to the segment `start`–`end`. */
export function distanceToSegment(point: Point, start: Point, end: Point): number {
  const dx = end.x - start.x;
  const dy = end.y - start.y;
  const lengthSquared = dx * dx + dy * dy;
  if (lengthSquared === 0) {
    return Math.hypot(point.x - start.x, point.y - start.y);
  }
  const t = clamp(((point.x - start.x) * dx + (point.y - start.y) * dy) / lengthSquared, 0, 1);
  return Math.hypot(point.x - (start.x + t * dx), point.y - (start.y + t * dy));
}

/** Approximate on-screen width of a text shape (no canvas measuring in pure code). */
export function textWidth(shape: TextShape): number {
  const longest = shape.text.split("\n").reduce((max, line) => Math.max(max, line.length), 0);
  return Math.max(shape.fontSize, longest * shape.fontSize * 0.58);
}

export function shapeBounds(shape: Shape): Rect {
  switch (shape.kind) {
    case "arrow":
    case "line": {
      const rect = normalizeRect(shape.start, shape.end);
      return inflateRect(rect, shape.strokeWidth / 2);
    }
    case "rectangle":
    case "ellipse":
      return inflateRect(shape.rect, shape.strokeWidth / 2);
    case "pixelate":
    case "blur":
    case "redact":
    case "sticker":
      return shape.rect;
    case "pen":
    case "highlighter": {
      const first = shape.points[0];
      if (first === undefined) {
        return { x: 0, y: 0, width: 0, height: 0 };
      }
      let left = first.x;
      let top = first.y;
      let right = first.x;
      let bottom = first.y;
      for (const point of shape.points) {
        left = Math.min(left, point.x);
        top = Math.min(top, point.y);
        right = Math.max(right, point.x);
        bottom = Math.max(bottom, point.y);
      }
      return inflateRect({ x: left, y: top, width: right - left, height: bottom - top }, shape.strokeWidth / 2);
    }
    case "text":
      return {
        x: shape.position.x,
        y: shape.position.y - shape.fontSize,
        width: textWidth(shape),
        height: shape.fontSize * 1.35,
      };
    case "step": {
      const radius = shape.radius + shape.strokeWidth / 2;
      return {
        x: shape.center.x - radius,
        y: shape.center.y - radius,
        width: radius * 2,
        height: radius * 2,
      };
    }
  }
}

/** True when `point` (image pixels) should select `shape`. */
export function hitTestShape(shape: Shape, point: Point, tolerance = 4): boolean {
  const reach = tolerance + shape.strokeWidth / 2;
  switch (shape.kind) {
    case "arrow":
    case "line":
      return distanceToSegment(point, shape.start, shape.end) <= reach + 2;
    case "pen":
    case "highlighter":
      return shape.points.some((candidate, index) => {
        const previous = shape.points[index - 1];
        if (previous === undefined) {
          return Math.hypot(candidate.x - point.x, candidate.y - point.y) <= reach;
        }
        return distanceToSegment(point, previous, candidate) <= reach;
      });
    case "rectangle":
    case "ellipse":
    case "pixelate":
    case "blur":
    case "redact":
    case "sticker":
    case "text":
    case "step":
      return pointInRect(point, inflateRect(shapeBounds(shape), tolerance));
  }
}

/** Topmost shape under the point, or `null`. */
export function shapeAt(shapes: readonly Shape[], point: Point, tolerance = 4): Shape | null {
  for (let index = shapes.length - 1; index >= 0; index -= 1) {
    const shape = shapes[index];
    if (shape !== undefined && hitTestShape(shape, point, tolerance)) {
      return shape;
    }
  }
  return null;
}

function mapPoint(point: Point, from: Rect, to: Rect): Point {
  const scaleX = from.width === 0 ? 1 : to.width / from.width;
  const scaleY = from.height === 0 ? 1 : to.height / from.height;
  return {
    x: to.x + (point.x - from.x) * scaleX,
    y: to.y + (point.y - from.y) * scaleY,
  };
}

function mapRect(rect: Rect, from: Rect, to: Rect): Rect {
  const start = mapPoint({ x: rect.x, y: rect.y }, from, to);
  const scaleX = from.width === 0 ? 1 : to.width / from.width;
  const scaleY = from.height === 0 ? 1 : to.height / from.height;
  return { x: start.x, y: start.y, width: rect.width * scaleX, height: rect.height * scaleY };
}

/** Moves a shape, keeping every other property untouched. */
export function translateShape(shape: Shape, delta: Point): Shape {
  switch (shape.kind) {
    case "arrow":
    case "line":
      return {
        ...shape,
        start: { x: shape.start.x + delta.x, y: shape.start.y + delta.y },
        end: { x: shape.end.x + delta.x, y: shape.end.y + delta.y },
      };
    case "rectangle":
    case "ellipse":
    case "pixelate":
    case "blur":
    case "redact":
    case "sticker":
      return { ...shape, rect: { ...shape.rect, x: shape.rect.x + delta.x, y: shape.rect.y + delta.y } };
    case "pen":
    case "highlighter":
      return {
        ...shape,
        points: shape.points.map((point) => ({ x: point.x + delta.x, y: point.y + delta.y })),
      };
    case "text":
      return {
        ...shape,
        position: { x: shape.position.x + delta.x, y: shape.position.y + delta.y },
      };
    case "step":
      return { ...shape, center: { x: shape.center.x + delta.x, y: shape.center.y + delta.y } };
  }
}

/** Fits a shape into a new bounding box (used by the resize handles). */
export function scaleShape(shape: Shape, from: Rect, to: Rect): Shape {
  switch (shape.kind) {
    case "arrow":
    case "line":
      return { ...shape, start: mapPoint(shape.start, from, to), end: mapPoint(shape.end, from, to) };
    case "rectangle":
    case "ellipse":
    case "pixelate":
    case "blur":
    case "redact":
    case "sticker":
      return { ...shape, rect: mapRect(shape.rect, from, to) };
    case "pen":
    case "highlighter":
      return { ...shape, points: shape.points.map((point) => mapPoint(point, from, to)) };
    case "text": {
      const scaleY = from.height === 0 ? 1 : to.height / from.height;
      return {
        ...shape,
        position: mapPoint(shape.position, from, to),
        fontSize: Math.max(8, shape.fontSize * scaleY),
      };
    }
    case "step": {
      const scaleY = from.height === 0 ? 1 : to.height / from.height;
      return { ...shape, center: mapPoint(shape.center, from, to), radius: Math.max(4, shape.radius * scaleY) };
    }
  }
}

/** Handle centres for a bounding box. */
export function handlePoints(bounds: Rect): { handle: Handle; point: Point }[] {
  const left = bounds.x;
  const top = bounds.y;
  const right = rectRight(bounds);
  const bottom = rectBottom(bounds);
  const middleX = left + bounds.width / 2;
  const middleY = top + bounds.height / 2;
  return [
    { handle: "nw", point: { x: left, y: top } },
    { handle: "n", point: { x: middleX, y: top } },
    { handle: "ne", point: { x: right, y: top } },
    { handle: "e", point: { x: right, y: middleY } },
    { handle: "se", point: { x: right, y: bottom } },
    { handle: "s", point: { x: middleX, y: bottom } },
    { handle: "sw", point: { x: left, y: bottom } },
    { handle: "w", point: { x: left, y: middleY } },
  ];
}

/** Handle under the point, in image pixels. */
export function handleAt(bounds: Rect, point: Point, radius = HANDLE_HIT_RADIUS): Handle | null {
  for (const { handle, point: centre } of handlePoints(bounds)) {
    if (Math.abs(point.x - centre.x) <= radius && Math.abs(point.y - centre.y) <= radius) {
      return handle;
    }
  }
  return null;
}

export function cursorForHandle(handle: Handle): string {
  switch (handle) {
    case "nw":
    case "se":
      return "nwse-resize";
    case "ne":
    case "sw":
      return "nesw-resize";
    case "n":
    case "s":
      return "ns-resize";
    case "e":
    case "w":
      return "ew-resize";
  }
}

/** Drags one handle of `bounds` to `point`, keeping the box at least `MIN_SHAPE_SIZE`. */
export function resizeBounds(bounds: Rect, handle: Handle, point: Point): Rect {
  let left = bounds.x;
  let top = bounds.y;
  let right = rectRight(bounds);
  let bottom = rectBottom(bounds);

  if (handle.includes("w")) {
    left = Math.min(point.x, right - MIN_SHAPE_SIZE);
  }
  if (handle.includes("e")) {
    right = Math.max(point.x, left + MIN_SHAPE_SIZE);
  }
  if (handle.includes("n")) {
    top = Math.min(point.y, bottom - MIN_SHAPE_SIZE);
  }
  if (handle.includes("s")) {
    bottom = Math.max(point.y, top + MIN_SHAPE_SIZE);
  }
  return { x: left, y: top, width: right - left, height: bottom - top };
}

export interface StyleSnapshot {
  readonly color: string;
  readonly strokeWidth: number;
  /** Censor effect; tools other than `redact` ignore it. Defaults to `solid`. */
  readonly redactMode?: RedactMode;
}

/** Inserts or replaces a shape by id. */
export function withShape(state: EditorState, shape: Shape): EditorState {
  const index = state.shapes.findIndex((candidate) => candidate.id === shape.id);
  if (index < 0) {
    return { ...state, shapes: [...state.shapes, shape] };
  }
  const shapes = state.shapes.slice();
  shapes[index] = shape;
  return { ...state, shapes };
}

export function withoutShape(state: EditorState, id: string): EditorState {
  return { ...state, shapes: state.shapes.filter((shape) => shape.id !== id) };
}

export function findShape(state: EditorState, id: string | null): Shape | null {
  if (id === null) {
    return null;
  }
  return state.shapes.find((shape) => shape.id === id) ?? null;
}

export function createStepShape(center: Point, style: StyleSnapshot, index: number): StepShape {
  return {
    id: nextShapeId(),
    kind: "step",
    center,
    radius: style.strokeWidth * 3 + 6,
    strokeWidth: style.strokeWidth,
    color: style.color,
    index,
  };
}

/** Shape for a tool that is dragged out from `start` to `end`. */
export function createDragShape(
  kind: Exclude<ShapeKind, "text" | "step" | "sticker">,
  start: Point,
  end: Point,
  style: StyleSnapshot,
): Shape {
  const id = nextShapeId();
  switch (kind) {
    case "arrow":
      return { id, kind, start, end, color: style.color, strokeWidth: style.strokeWidth };
    case "line":
      return { id, kind, start, end, color: style.color, strokeWidth: style.strokeWidth };
    case "rectangle":
    case "ellipse":
      return {
        id,
        kind,
        rect: normalizeRect(start, end),
        color: style.color,
        strokeWidth: style.strokeWidth,
      };
    case "pixelate":
      return {
        id,
        kind,
        rect: normalizeRect(start, end),
        block: DEFAULT_BLOCK,
        color: style.color,
        strokeWidth: style.strokeWidth,
      };
    case "blur":
      return {
        id,
        kind,
        rect: normalizeRect(start, end),
        radius: DEFAULT_BLUR_RADIUS,
        color: style.color,
        strokeWidth: style.strokeWidth,
      };
    case "redact":
      return {
        id,
        kind,
        rect: normalizeRect(start, end),
        // A censor block is always opaque black: a themed colour could still leak shapes.
        color: REDACT_COLOR,
        strokeWidth: style.strokeWidth,
        mode: style.redactMode ?? "solid",
      };
    case "pen":
      return { id, kind, points: [start, end], color: style.color, strokeWidth: style.strokeWidth };
    case "highlighter":
      return {
        id,
        kind,
        points: [start, end],
        color: style.color,
        strokeWidth: Math.max(style.strokeWidth * 3, 10),
      };
  }
}

/** Emoji or image sticker placed inside `rect` (an image keeps its aspect ratio). */
export function createStickerShape(
  rect: Rect,
  glyph: string,
  src: string | null,
  style: StyleSnapshot,
): StickerShape {
  return {
    id: nextShapeId(),
    kind: "sticker",
    rect,
    glyph,
    src,
    color: style.color,
    strokeWidth: style.strokeWidth,
  };
}

/** Empty text shape; the caller opens the inline editor and fills the text in. */
export function createTextShape(position: Point, style: StyleSnapshot): TextShape {
  return {
    id: nextShapeId(),
    kind: "text",
    position,
    text: "",
    fontSize: Math.max(14, style.strokeWidth * 6),
    color: style.color,
    strokeWidth: style.strokeWidth,
  };
}

export type { ShapeBase };
