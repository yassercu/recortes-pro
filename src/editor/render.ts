/**
 * Canvas renderer for the annotation editor.
 *
 * Shapes are drawn in image coordinates under a single view transform, so the exact same
 * code paints the zoomed workspace and the 1:1 export.
 */
import {
  handlePoints,
  intersectRect,
  rectBottom,
  rectRight,
  redactDownscale,
  shapeBounds,
  type Rect,
  type RedactShape,
  type Shape,
  type StickerShape,
} from "./model";

/** CSS pixels per image pixel plus the image origin in CSS pixels. */
export interface View {
  readonly scale: number;
  readonly offsetX: number;
  readonly offsetY: number;
}

export interface Scene {
  readonly base: CanvasImageSource;
  readonly baseWidth: number;
  readonly baseHeight: number;
  readonly shapes: readonly Shape[];
  readonly view: View;
  readonly selectedId: string | null;
  readonly draft: Shape | null;
  readonly crop: Rect | null;
}

const FONT_STACK = '"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif';
const EMOJI_FONT_STACK = '"Segoe UI Emoji", "Segoe UI", system-ui, sans-serif';
const SELECTION_COLOR = "#C9F458";
const HANDLE_SIZE = 8;
const HANDLE_FILL = "#14201B";

export function drawScene(ctx: CanvasRenderingContext2D, scene: Scene): void {
  const { view } = scene;
  ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);

  ctx.imageSmoothingEnabled = view.scale < 1;
  ctx.drawImage(
    scene.base,
    view.offsetX,
    view.offsetY,
    scene.baseWidth * view.scale,
    scene.baseHeight * view.scale,
  );

  ctx.save();
  ctx.translate(view.offsetX, view.offsetY);
  ctx.scale(view.scale, view.scale);
  for (const shape of scene.shapes) {
    drawShape(ctx, shape, scene);
  }
  if (scene.draft !== null) {
    drawShape(ctx, scene.draft, scene);
  }
  ctx.restore();

  if (scene.crop !== null) {
    drawCropMask(ctx, scene.crop, view);
  }

  const selected = scene.selectedId === null
    ? null
    : scene.shapes.find((shape) => shape.id === scene.selectedId) ?? null;
  if (selected !== null) {
    drawSelection(ctx, shapeBounds(selected), view);
  }
}

/** One shape, in image coordinates (the caller has already applied the view). */
export function drawShape(ctx: CanvasRenderingContext2D, shape: Shape, scene: Scene): void {
  ctx.save();
  ctx.strokeStyle = shape.color;
  ctx.fillStyle = shape.color;
  ctx.lineWidth = shape.strokeWidth;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";

  switch (shape.kind) {
    case "arrow": {
      drawLine(ctx, shape.start, shape.end);
      drawArrowHead(ctx, shape.start, shape.end, shape.strokeWidth);
      break;
    }
    case "line":
      drawLine(ctx, shape.start, shape.end);
      break;
    case "rectangle":
      ctx.strokeRect(shape.rect.x, shape.rect.y, shape.rect.width, shape.rect.height);
      break;
    case "ellipse": {
      const centreX = shape.rect.x + shape.rect.width / 2;
      const centreY = shape.rect.y + shape.rect.height / 2;
      ctx.beginPath();
      ctx.ellipse(
        centreX,
        centreY,
        Math.max(0.5, shape.rect.width / 2),
        Math.max(0.5, shape.rect.height / 2),
        0,
        0,
        Math.PI * 2,
      );
      ctx.stroke();
      break;
    }
    case "pen":
      drawPath(ctx, shape.points);
      break;
    case "highlighter":
      ctx.globalCompositeOperation = "multiply";
      ctx.globalAlpha = 0.35;
      drawPath(ctx, shape.points);
      break;
    case "text": {
      ctx.font = `600 ${shape.fontSize}px ${FONT_STACK}`;
      ctx.textBaseline = "alphabetic";
      const lines = shape.text.split("\n");
      lines.forEach((line, index) => {
        ctx.fillText(line, shape.position.x, shape.position.y + index * shape.fontSize * 1.25);
      });
      break;
    }
    case "step": {
      ctx.beginPath();
      ctx.arc(shape.center.x, shape.center.y, shape.radius, 0, Math.PI * 2);
      ctx.fillStyle = shape.color;
      ctx.fill();
      ctx.fillStyle = contrastText(shape.color);
      ctx.font = `700 ${Math.round(shape.radius * 1.15)}px ${FONT_STACK}`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(String(shape.index), shape.center.x, shape.center.y + 0.5);
      break;
    }
    case "pixelate":
      drawPixelate(ctx, scene, shape.rect, shape.block);
      break;
    case "blur":
      drawBlur(ctx, scene, shape.rect, shape.radius);
      break;
    case "redact":
      drawRedact(ctx, scene, shape);
      break;
    case "sticker":
      drawSticker(ctx, shape);
      break;
  }
  ctx.restore();
}

/**
 * Decoded sticker images keyed by `src`.
 *
 * {@link preloadSticker} fills the cache, so the export (`renderFlattened`) can draw in the
 * same tick; until an image is loaded the shape paints nothing instead of blocking.
 */
const stickerImages = new Map<string, HTMLImageElement>();

/** Decodes `src` once so later draws and the PNG export stay synchronous. */
export function preloadSticker(src: string): Promise<void> {
  if (stickerImages.has(src)) {
    return Promise.resolve();
  }
  return new Promise((resolve, reject) => {
    const image = new Image();
    image.onload = () => {
      stickerImages.set(src, image);
      resolve();
    };
    image.onerror = () => {
      reject(new Error("No se pudo cargar la imagen del sticker"));
    };
    image.src = src;
  });
}

function drawSticker(ctx: CanvasRenderingContext2D, shape: StickerShape): void {
  if (shape.src !== null) {
    const image = stickerImages.get(shape.src);
    if (image !== undefined) {
      drawContained(ctx, image, shape.rect);
    }
    return;
  }
  ctx.font = `${Math.round(shape.rect.height)}px ${EMOJI_FONT_STACK}`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillStyle = shape.color;
  ctx.fillText(shape.glyph, shape.rect.x + shape.rect.width / 2, shape.rect.y + shape.rect.height / 2);
}

/** Fits `image` inside `rect` without distorting it, centred. */
function drawContained(ctx: CanvasRenderingContext2D, image: HTMLImageElement, rect: Rect): void {
  const naturalWidth = image.naturalWidth > 0 ? image.naturalWidth : image.width;
  const naturalHeight = image.naturalHeight > 0 ? image.naturalHeight : image.height;
  if (naturalWidth <= 0 || naturalHeight <= 0) {
    return;
  }
  const scale = Math.min(rect.width / naturalWidth, rect.height / naturalHeight);
  const width = naturalWidth * scale;
  const height = naturalHeight * scale;
  ctx.drawImage(
    image,
    rect.x + (rect.width - width) / 2,
    rect.y + (rect.height - height) / 2,
    width,
    height,
  );
}

function drawLine(ctx: CanvasRenderingContext2D, start: { x: number; y: number }, end: { x: number; y: number }): void {
  ctx.beginPath();
  ctx.moveTo(start.x, start.y);
  ctx.lineTo(end.x, end.y);
  ctx.stroke();
}

function drawPath(ctx: CanvasRenderingContext2D, points: readonly { x: number; y: number }[]): void {
  const first = points[0];
  if (first === undefined) {
    return;
  }
  ctx.beginPath();
  ctx.moveTo(first.x, first.y);
  if (points.length === 1) {
    ctx.lineTo(first.x + 0.1, first.y);
  } else {
    for (let index = 1; index < points.length; index += 1) {
      const point = points[index];
      if (point !== undefined) {
        ctx.lineTo(point.x, point.y);
      }
    }
  }
  ctx.stroke();
}

function drawArrowHead(
  ctx: CanvasRenderingContext2D,
  start: { x: number; y: number },
  end: { x: number; y: number },
  width: number,
): void {
  const angle = Math.atan2(end.y - start.y, end.x - start.x);
  const length = Math.max(10, width * 4);
  const spread = Math.PI / 7;
  ctx.beginPath();
  ctx.moveTo(end.x, end.y);
  ctx.lineTo(end.x - length * Math.cos(angle - spread), end.y - length * Math.sin(angle - spread));
  ctx.lineTo(end.x - length * Math.cos(angle + spread), end.y - length * Math.sin(angle + spread));
  ctx.closePath();
  ctx.fill();
}

/** Censor pixelation strength: strong enough to hide text on a full-resolution capture. */
const REDACT_BLOCK = 24;

/** Paints a censor box with the effect the shape was created with. */
function drawRedact(ctx: CanvasRenderingContext2D, scene: Scene, shape: RedactShape): void {
  switch (shape.mode) {
    case "solid":
      ctx.fillStyle = shape.color;
      ctx.fillRect(shape.rect.x, shape.rect.y, shape.rect.width, shape.rect.height);
      return;
    case "blur":
      drawRedactBlur(ctx, scene, shape.rect);
      return;
    case "pixelate":
      drawPixelate(ctx, scene, shape.rect, REDACT_BLOCK);
      return;
  }
}

function drawPixelate(ctx: CanvasRenderingContext2D, scene: Scene, rect: Rect, block: number): void {
  const clipped = intersectRect(rect, { x: 0, y: 0, width: scene.baseWidth, height: scene.baseHeight });
  if (clipped === null) {
    return;
  }
  const size = Math.max(2, block);
  const smallWidth = Math.max(1, Math.round(clipped.width / size));
  const smallHeight = Math.max(1, Math.round(clipped.height / size));
  const small = document.createElement("canvas");
  small.width = smallWidth;
  small.height = smallHeight;
  const smallContext = small.getContext("2d");
  if (smallContext === null) {
    return;
  }
  smallContext.imageSmoothingEnabled = false;
  smallContext.drawImage(
    scene.base,
    clipped.x,
    clipped.y,
    clipped.width,
    clipped.height,
    0,
    0,
    smallWidth,
    smallHeight,
  );

  ctx.save();
  ctx.imageSmoothingEnabled = false;
  ctx.beginPath();
  ctx.rect(clipped.x, clipped.y, clipped.width, clipped.height);
  ctx.clip();
  ctx.drawImage(small, 0, 0, smallWidth, smallHeight, clipped.x, clipped.y, clipped.width, clipped.height);
  ctx.restore();
}

function drawBlur(ctx: CanvasRenderingContext2D, scene: Scene, rect: Rect, radius: number): void {
  const clipped = intersectRect(rect, { x: 0, y: 0, width: scene.baseWidth, height: scene.baseHeight });
  if (clipped === null) {
    return;
  }
  const deviceRadius = Math.max(1, radius * scene.view.scale);
  ctx.save();
  ctx.beginPath();
  ctx.rect(clipped.x, clipped.y, clipped.width, clipped.height);
  ctx.clip();
  ctx.filter = `blur(${deviceRadius}px)`;
  ctx.drawImage(
    scene.base,
    clipped.x,
    clipped.y,
    clipped.width,
    clipped.height,
    clipped.x,
    clipped.y,
    clipped.width,
    clipped.height,
  );
  ctx.filter = "none";
  ctx.restore();
}

/**
 * Scratch canvases for {@link drawRedactBlur}, reused across frames to avoid per-drag churn.
 *
 * They are module state on purpose: rendering is synchronous on the UI thread, so no two
 * censors can be blurring at the same time.
 */
const REDACT_SCRATCH: (HTMLCanvasElement | null)[] = [null, null, null, null, null];

/** Context of the reusable scratch canvas `index`, resized (and therefore cleared) to fit. */
function redactScratch(index: number, width: number, height: number): CanvasRenderingContext2D | null {
  const canvas = REDACT_SCRATCH[index] ?? document.createElement("canvas");
  REDACT_SCRATCH[index] = canvas;
  if (canvas.width !== width) {
    canvas.width = width;
  }
  if (canvas.height !== height) {
    canvas.height = height;
  }
  const context = canvas.getContext("2d");
  if (context === null) {
    return null;
  }
  context.setTransform(1, 0, 0, 1, 0, 0);
  context.globalAlpha = 1;
  context.globalCompositeOperation = "source-over";
  context.imageSmoothingEnabled = true;
  context.imageSmoothingQuality = "high";
  context.filter = "none";
  context.clearRect(0, 0, width, height);
  return context;
}

/**
 * Censor defocus: downscale, Gaussian blur and smooth upscale at image resolution.
 *
 * The generic {@link drawBlur} is a single soft pass scaled to the current zoom, which is
 * right for the «Desenfocar» tool but leaves letter shapes readable and facial features
 * recognisable at 1:1. The canvas `blur()` filter alone cannot fix that: it samples
 * transparent pixels outside the clamped bitmap, so a small blurred crop comes out
 * semi-transparent and the sharp original leaks through the censored box. This pipeline
 * averages real pixels instead, stays fully opaque and is deterministic in every host:
 *
 * 1. the rect is copied 1:1 into an offscreen that fully covers it;
 * 2. it is shrunk by {@link redactDownscale} so one pool pixel averages a whole block of
 *    source pixels (a 14 px glyph and a face's eyes and mouth never reach the pool);
 * 3. the small bitmap is tiled 3x3 into a padded canvas and blurred there, so the filter
 *    always samples real pixels and the cropped centre is fully opaque (a plain blur would
 *    fade the border and let the sharp source leak through the box);
 * 4. its centre is stretched back with high-quality smoothing and blurred once more at full
 *    size, which removes the block seams;
 * 5. the result is clipped to the rect and drawn under the caller's transform, which already
 *    maps image pixels to CSS pixels, so no radius scaling is applied here and the overlay
 *    (scale ≈ 1/scaleX) and the flat export (scale 1) hide exactly the same pixels.
 */
function drawRedactBlur(ctx: CanvasRenderingContext2D, scene: Scene, rect: Rect): void {
  const frame: Rect = { x: 0, y: 0, width: scene.baseWidth, height: scene.baseHeight };
  const clipped = intersectRect(rect, frame);
  if (clipped === null) {
    return;
  }
  const width = Math.max(1, Math.round(clipped.width));
  const height = Math.max(1, Math.round(clipped.height));
  const factor = redactDownscale(width, height);
  const poolWidth = Math.max(1, Math.round(width / factor));
  const poolHeight = Math.max(1, Math.round(height / factor));
  const poolRadius = Math.max(1, Math.round(factor * 0.6));
  const smoothRadius = Math.max(1, Math.round(factor * 0.4));

  const frameContext = redactScratch(0, width, height);
  const poolContext = redactScratch(1, poolWidth, poolHeight);
  const paddedContext = redactScratch(2, poolWidth * 3, poolHeight * 3);
  const blurredContext = redactScratch(3, poolWidth * 3, poolHeight * 3);
  const smoothContext = redactScratch(4, width, height);
  if (
    frameContext === null ||
    poolContext === null ||
    paddedContext === null ||
    blurredContext === null ||
    smoothContext === null
  ) {
    return;
  }

  frameContext.drawImage(
    scene.base,
    clipped.x,
    clipped.y,
    clipped.width,
    clipped.height,
    0,
    0,
    width,
    height,
  );

  poolContext.drawImage(frameContext.canvas, 0, 0, width, height, 0, 0, poolWidth, poolHeight);

  // Tile the pool 3x3 so the filter always samples real pixels: blurring the pool alone would
  // fade its border to transparent and, composited over the rect, leak the sharp source.
  for (let row = 0; row < 3; row += 1) {
    for (let column = 0; column < 3; column += 1) {
      paddedContext.drawImage(
        poolContext.canvas,
        0,
        0,
        poolWidth,
        poolHeight,
        column * poolWidth,
        row * poolHeight,
        poolWidth,
        poolHeight,
      );
    }
  }
  blurredContext.drawImage(paddedContext.canvas, 0, 0);
  blurredContext.filter = `blur(${poolRadius}px)`;
  blurredContext.drawImage(paddedContext.canvas, 0, 0);
  blurredContext.filter = "none";

  smoothContext.drawImage(
    blurredContext.canvas,
    poolWidth,
    poolHeight,
    poolWidth,
    poolHeight,
    0,
    0,
    width,
    height,
  );

  frameContext.clearRect(0, 0, width, height);
  frameContext.drawImage(smoothContext.canvas, 0, 0, width, height, 0, 0, width, height);
  frameContext.filter = `blur(${smoothRadius}px)`;
  frameContext.drawImage(smoothContext.canvas, 0, 0, width, height, 0, 0, width, height);
  frameContext.filter = "none";

  ctx.save();
  ctx.beginPath();
  ctx.rect(clipped.x, clipped.y, clipped.width, clipped.height);
  ctx.clip();
  ctx.drawImage(frameContext.canvas, 0, 0, width, height, clipped.x, clipped.y, width, height);
  ctx.restore();
}

function drawSelection(ctx: CanvasRenderingContext2D, bounds: Rect, view: View): void {
  const left = bounds.x * view.scale + view.offsetX;
  const top = bounds.y * view.scale + view.offsetY;
  const width = bounds.width * view.scale;
  const height = bounds.height * view.scale;

  ctx.save();
  ctx.strokeStyle = SELECTION_COLOR;
  ctx.lineWidth = 1;
  ctx.setLineDash([4, 3]);
  ctx.strokeRect(left - 1, top - 1, width + 2, height + 2);

  ctx.setLineDash([]);
  for (const { point } of handlePoints(bounds)) {
    const x = point.x * view.scale + view.offsetX;
    const y = point.y * view.scale + view.offsetY;
    ctx.fillStyle = SELECTION_COLOR;
    ctx.fillRect(x - HANDLE_SIZE / 2, y - HANDLE_SIZE / 2, HANDLE_SIZE, HANDLE_SIZE);
    ctx.strokeStyle = HANDLE_FILL;
    ctx.lineWidth = 1;
    ctx.strokeRect(x - HANDLE_SIZE / 2 + 0.5, y - HANDLE_SIZE / 2 + 0.5, HANDLE_SIZE - 1, HANDLE_SIZE - 1);
  }
  ctx.restore();
}

function drawCropMask(ctx: CanvasRenderingContext2D, crop: Rect, view: View): void {
  const left = crop.x * view.scale + view.offsetX;
  const top = crop.y * view.scale + view.offsetY;
  const right = rectRight(crop) * view.scale + view.offsetX;
  const bottom = rectBottom(crop) * view.scale + view.offsetY;

  ctx.save();
  ctx.fillStyle = "rgba(8, 14, 11, 0.55)";
  ctx.beginPath();
  ctx.rect(0, 0, ctx.canvas.width, ctx.canvas.height);
  ctx.rect(left, top, right - left, bottom - top);
  ctx.fill("evenodd");
  ctx.strokeStyle = SELECTION_COLOR;
  ctx.lineWidth = 1.5;
  ctx.strokeRect(left + 0.5, top + 0.5, right - left - 1, bottom - top - 1);
  ctx.restore();
}

/** Renders the flattened image at native resolution into a fresh canvas. */
export function renderFlattened(
  base: CanvasImageSource,
  width: number,
  height: number,
  shapes: readonly Shape[],
): HTMLCanvasElement {
  const output = document.createElement("canvas");
  output.width = Math.max(1, Math.round(width));
  output.height = Math.max(1, Math.round(height));
  const ctx = output.getContext("2d");
  if (ctx === null) {
    throw new Error("No se pudo crear el lienzo de exportación");
  }
  drawScene(ctx, {
    base,
    baseWidth: output.width,
    baseHeight: output.height,
    shapes,
    view: { scale: 1, offsetX: 0, offsetY: 0 },
    selectedId: null,
    draft: null,
    crop: null,
  });
  return output;
}

/** Black or white text, whichever reads better on `color`. */
export function contrastText(color: string): string {
  const parsed = /^#?([0-9a-f]{6})$/i.exec(color.trim());
  if (parsed === null) {
    return "#FFFFFF";
  }
  const value = Number.parseInt(parsed[1] ?? "000000", 16);
  const red = (value >> 16) & 0xff;
  const green = (value >> 8) & 0xff;
  const blue = value & 0xff;
  const luminance = (0.299 * red + 0.587 * green + 0.114 * blue) / 255;
  return luminance > 0.6 ? "#14201B" : "#FFFFFF";
}
