/**
 * The fullscreen viewer's zoom maths (spec `visual-zoom`): pure, so vitest
 * runs it without a DOM. A view is the content's scale and the offset of its
 * top-left corner inside the stage, in CSS pixels.
 */

export const MIN_SCALE = 0.1;
export const MAX_SCALE = 10;
/** One button press or key: this much bigger or smaller. */
export const STEP = 1.25;

export interface Size {
  w: number;
  h: number;
}

export interface View {
  scale: number;
  x: number;
  y: number;
}

export function clampScale(scale: number): number {
  return Math.min(MAX_SCALE, Math.max(MIN_SCALE, scale));
}

/** The content centred in the stage at `scale`. */
export function centred(content: Size, stage: Size, scale: number): View {
  const s = clampScale(scale);
  return { scale: s, x: (stage.w - content.w * s) / 2, y: (stage.h - content.h * s) / 2 };
}

/**
 * Fitted to the stage with `margin` pixels around it; never enlarged past its
 * own size, so a small picture is not blown up.
 */
export function fit(content: Size, stage: Size, margin = 16): View {
  if (content.w <= 0 || content.h <= 0) return { scale: 1, x: 0, y: 0 };
  const room = { w: Math.max(1, stage.w - 2 * margin), h: Math.max(1, stage.h - 2 * margin) };
  return centred(content, stage, Math.min(1, room.w / content.w, room.h / content.h));
}

/**
 * Zoomed by `factor` keeping the content point under `at` (stage coordinates)
 * where it is.
 */
export function zoomAt(view: View, factor: number, at: { x: number; y: number }): View {
  const scale = clampScale(view.scale * factor);
  const k = scale / view.scale;
  return { scale, x: at.x - (at.x - view.x) * k, y: at.y - (at.y - view.y) * k };
}

/** The wheel's zoom factor: smooth for trackpads, one step per notch for mice. */
export function wheelFactor(deltaY: number, deltaMode = 0): number {
  const pixels = deltaMode === 1 ? deltaY * 16 : deltaMode === 2 ? deltaY * 400 : deltaY;
  return Math.exp(-pixels * 0.002);
}

/** The scale as the viewer shows it: `137%`. */
export function percent(scale: number): string {
  return `${Math.round(scale * 100)}%`;
}
