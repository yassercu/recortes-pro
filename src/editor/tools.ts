/**
 * Pointer interaction state machine.
 *
 * Tools work in image coordinates; the host (main.ts) owns the canvas, the view
 * transform, history and painting, and exposes exactly what the tool needs through
 * {@link ToolContext}.
 */
import {
  MIN_SHAPE_SIZE,
  clamp,
  createDragShape,
  createStepShape,
  findShape,
  handleAt,
  normalizeRect,
  pointInRect,
  resizeBounds,
  scaleShape,
  shapeAt,
  shapeBounds,
  translateShape,
  withShape,
  type EditorState,
  type Handle,
  type Point,
  type Rect,
  type RedactMode,
  type Shape,
  type ShapeKind,
  type ToolName,
} from "./model";

export interface ToolStyle {
  readonly color: string;
  readonly strokeWidth: number;
  /** Censor effect applied to new `redact` shapes; defaults to `solid`. */
  readonly redactMode?: RedactMode;
}

export interface ToolContext {
  state(): EditorState;
  style(): ToolStyle;
  selectedId(): string | null;
  select(id: string | null): void;
  /** Applies a change and records it in the undo history. */
  commit(next: EditorState): void;
  /** Draft shape that is not part of the state yet. */
  showDraft(shape: Shape | null): void;
  /** Live state used while dragging an existing shape. */
  showPreview(state: EditorState | null): void;
  cropPreview(rect: Rect | null): void;
  applyCrop(rect: Rect): void;
  beginText(position: Point): void;
  setCursor(cursor: string): void;
}

type DragKind = Exclude<ShapeKind, "text" | "step" | "sticker">;

type Interaction =
  | { kind: "create"; tool: DragKind; start: Point; shape: Shape }
  | { kind: "move"; id: string; start: Point; preview: EditorState }
  | { kind: "resize"; id: string; handle: Handle; bounds: Rect; preview: EditorState }
  | { kind: "crop"; start: Point };

/** Tools that draw by dragging. */
const DRAG_TOOLS: readonly DragKind[] = [
  "arrow",
  "rectangle",
  "ellipse",
  "line",
  "pen",
  "highlighter",
  "pixelate",
  "blur",
  "redact",
];

function isDragTool(tool: ToolName | ShapeKind): tool is DragKind {
  return DRAG_TOOLS.includes(tool as DragKind);
}

export class ToolController {
  private interaction: Interaction | null = null;

  constructor(private readonly ctx: ToolContext) {}

  get active(): boolean {
    return this.interaction !== null;
  }

  pointerDown(tool: ToolName, point: Point): void {
    switch (tool) {
      case "select":
        this.startSelect(point);
        return;
      case "crop": {
        this.interaction = { kind: "crop", start: point };
        this.ctx.cropPreview(normalizeRect(point, point));
        return;
      }
      case "text":
        this.ctx.beginText(point);
        return;
      case "step": {
        const state = this.ctx.state();
        const shape = createStepShape(point, this.ctx.style(), state.nextStep);
        this.ctx.commit({ shapes: [...state.shapes, shape], nextStep: state.nextStep + 1 });
        return;
      }
      default: {
        if (!isDragTool(tool)) {
          return;
        }
        const shape = createDragShape(tool, point, point, this.ctx.style());
        this.interaction = { kind: "create", tool, start: point, shape };
        this.ctx.showDraft(shape);
      }
    }
  }

  pointerMove(point: Point): void {
    const interaction = this.interaction;
    if (interaction === null) {
      return;
    }

    switch (interaction.kind) {
      case "create": {
        interaction.shape = extendShape(interaction.shape, interaction.start, point);
        this.ctx.showDraft(interaction.shape);
        return;
      }
      case "move": {
        const shape = findShape(interaction.preview, interaction.id);
        if (shape === null) {
          return;
        }
        const moved = translateShape(shape, { x: point.x - interaction.start.x, y: point.y - interaction.start.y });
        const preview = withShape(interaction.preview, moved);
        interaction.preview = preview;
        this.ctx.showPreview(preview);
        return;
      }
      case "resize": {
        const shape = findShape(interaction.preview, interaction.id);
        if (shape === null) {
          return;
        }
        const bounds = resizeBounds(interaction.bounds, interaction.handle, point);
        const resized = scaleShape(shape, shapeBounds(shape), bounds);
        const preview = withShape(interaction.preview, resized);
        interaction.preview = preview;
        this.ctx.showPreview(preview);
        return;
      }
      case "crop":
        this.ctx.cropPreview(normalizeRect(interaction.start, point));
        return;
    }
  }

  pointerUp(point: Point): void {
    const interaction = this.interaction;
    this.interaction = null;
    if (interaction === null) {
      return;
    }

    switch (interaction.kind) {
      case "create": {
        this.ctx.showDraft(null);
        const shape = extendShape(interaction.shape, interaction.start, point);
        if (!isUsable(shape)) {
          return;
        }
        const state = this.ctx.state();
        this.ctx.commit(withShape(state, shape));
        if (isDragTool(shape.kind)) {
          this.ctx.select(shape.id);
        }
        return;
      }
      case "move":
      case "resize": {
        this.ctx.showPreview(null);
        this.ctx.commit(interaction.preview);
        return;
      }
      case "crop": {
        const rect = normalizeRect(interaction.start, point);
        this.ctx.cropPreview(null);
        if (rect.width >= MIN_SHAPE_SIZE && rect.height >= MIN_SHAPE_SIZE) {
          this.ctx.applyCrop(rect);
        }
        return;
      }
    }
  }

  /** Esc during a drag: drops the in-flight interaction. */
  cancel(): void {
    const interaction = this.interaction;
    this.interaction = null;
    if (interaction === null) {
      return;
    }
    if (interaction.kind === "create") {
      this.ctx.showDraft(null);
    } else if (interaction.kind === "move" || interaction.kind === "resize") {
      this.ctx.showPreview(null);
    } else {
      this.ctx.cropPreview(null);
    }
  }

  /** Hover feedback for the select tool. */
  hover(point: Point): void {
    if (this.interaction !== null) {
      this.ctx.setCursor("crosshair");
      return;
    }
    const selected = findShape(this.ctx.state(), this.ctx.selectedId());
    if (selected !== null) {
      const handle = handleAt(shapeBounds(selected), point);
      if (handle !== null) {
        this.ctx.setCursor(handleCursor(handle));
        return;
      }
    }
    const hit = shapeAt(this.ctx.state().shapes, point);
    this.ctx.setCursor(hit !== null ? "move" : "default");
  }

  private startSelect(point: Point): void {
    const state = this.ctx.state();
    const selected = findShape(state, this.ctx.selectedId());

    if (selected !== null) {
      const bounds = shapeBounds(selected);
      const handle = handleAt(bounds, point);
      if (handle !== null) {
        this.interaction = { kind: "resize", id: selected.id, handle, bounds, preview: state };
        return;
      }
      if (pointInRect(point, bounds)) {
        this.interaction = { kind: "move", id: selected.id, start: point, preview: state };
        return;
      }
    }

    const hit = shapeAt(state.shapes, point);
    this.ctx.select(hit === null ? null : hit.id);
    if (hit !== null) {
      this.interaction = { kind: "move", id: hit.id, start: point, preview: state };
    }
  }
}

/** Recomputes the shape being dragged out between `start` and `point`. */
export function extendShape(shape: Shape, start: Point, point: Point): Shape {
  switch (shape.kind) {
    case "arrow":
    case "line":
      return { ...shape, end: point };
    case "rectangle":
    case "ellipse":
    case "pixelate":
    case "blur":
    case "redact":
      return { ...shape, rect: normalizeRect(start, point) };
    case "pen":
    case "highlighter": {
      const last = shape.points[shape.points.length - 1];
      if (last !== undefined && Math.hypot(last.x - point.x, last.y - point.y) < 1.5) {
        return shape;
      }
      return { ...shape, points: [...shape.points, point] };
    }
    default:
      return shape;
  }
}

/** Drops accidental clicks that would leave invisible shapes behind. */
function isUsable(shape: Shape): boolean {
  switch (shape.kind) {
    case "rectangle":
    case "ellipse":
    case "pixelate":
    case "blur":
    case "redact":
      return shape.rect.width >= MIN_SHAPE_SIZE && shape.rect.height >= MIN_SHAPE_SIZE;
    case "arrow":
    case "line":
      return Math.hypot(shape.end.x - shape.start.x, shape.end.y - shape.start.y) >= MIN_SHAPE_SIZE;
    case "pen":
    case "highlighter":
      return shape.points.length > 1;
    default:
      return true;
  }
}

function handleCursor(handle: Handle): string {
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

/** Keeps a point inside the image (used by the inline text editor). */
export function clampToImage(point: Point, width: number, height: number): Point {
  return {
    x: clamp(point.x, 0, width),
    y: clamp(point.y, 0, height),
  };
}
