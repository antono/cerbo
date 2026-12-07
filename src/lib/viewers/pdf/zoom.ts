/** Zoom steps of the PDF viewer, relative to "fit the width". */
export const ZOOM_STEPS = [0.5, 0.75, 1, 1.25, 1.5, 2, 3] as const;

/** The next zoom step after `zoom` in direction `dir` (+1 in, -1 out), clamped. */
export function stepZoom(zoom: number, dir: 1 | -1): number {
  if (dir > 0) return ZOOM_STEPS.find((z) => z > zoom + 1e-9) ?? ZOOM_STEPS[ZOOM_STEPS.length - 1];
  return [...ZOOM_STEPS].reverse().find((z) => z < zoom - 1e-9) ?? ZOOM_STEPS[0];
}

/**
 * The pdf.js scale that draws a page `pageWidth` points wide at `zoom` times
 * the width `available` (CSS pixels); 1 when nothing is known yet.
 */
export function fitScale(available: number, pageWidth: number, zoom: number): number {
  if (available <= 0 || pageWidth <= 0) return zoom;
  return (available / pageWidth) * zoom;
}
