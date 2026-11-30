/**
 * Applies the interface zoom (`zoom.ts`) to the app's webview. The webview
 * zoom scales everything, layout included, like a browser's zoom: CSS pixels
 * grow, so the window is narrower in CSS pixels and the responsive layout
 * reacts to it on its own.
 *
 * Android has no webview zoom in Tauri ("Plugin webview not initialized"):
 * there the page is scaled with CSS `zoom` on <html>, which reflows the
 * content to the narrower width the same way, though media queries still
 * see the real screen width. Desktop falls back to it when the webview zoom
 * fails.
 */

import { IS_ANDROID } from './platform';
import { clampZoom } from './zoom';

export async function applyZoom(zoom: number): Promise<void> {
  const factor = clampZoom(zoom);
  if (IS_ANDROID) {
    setCssZoom(factor, document.documentElement);
    return;
  }
  try {
    const { getCurrentWebview } = await import('@tauri-apps/api/webview');
    await getCurrentWebview().setZoom(factor);
  } catch (e) {
    console.error('Failed to set the interface zoom, scaling with CSS instead:', e);
    setCssZoom(factor, document.documentElement);
  }
}

/**
 * The CSS zoom on <html> (1 without one, so always 1 on the desktop). Under
 * it `getBoundingClientRect`, mouse coordinates and `innerWidth` are screen
 * pixels while `left`/`top` styles are zoomed pixels: divide by this factor
 * to place something at a measured spot.
 */
export function cssZoomFactor(root: { style: { zoom: string } } = document.documentElement): number {
  const z = parseFloat(root.style.zoom);
  return Number.isFinite(z) && z > 0 ? z : 1;
}

/** CSS `zoom` on `root`; 100% removes it. */
export function setCssZoom(factor: number, root: { style: { zoom: string } }): void {
  root.style.zoom = factor === 1 ? '' : String(factor);
}
