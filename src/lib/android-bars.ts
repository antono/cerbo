/**
 * Android's status and navigation bars follow the app theme, not the
 * system's: MainActivity.kt puts `CerboAndroid` on the page, and this hands
 * it the theme and the top bar's color. Anywhere else there is no bridge and
 * nothing happens.
 */

interface CerboAndroid {
  setSystemBars(dark: boolean, color: number): void;
}

/** `rgb(r, g, b)` or `rgba(r, g, b, a)` as an opaque Android ARGB int; null
 *  for anything else or a transparent color. */
export function cssColorToArgb(css: string): number | null {
  const m = /^rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)(?:\s*[,/]\s*([\d.]+%?))?\s*\)$/.exec(css.trim());
  if (!m) return null;
  if (m[4] !== undefined && parseFloat(m[4]) === 0) return null;
  const [r, g, b] = [m[1], m[2], m[3]].map((v) => Math.min(255, Number(v)));
  return ((0xff << 24) | (r << 16) | (g << 8) | b) | 0;
}

/** Tells the Android app the theme and the color behind the bars. */
export function syncSystemBars(dark: boolean): void {
  const bridge = (window as unknown as { CerboAndroid?: CerboAndroid }).CerboAndroid;
  if (!bridge) return;
  const toolbar = document.querySelector('.window-toolbar');
  const color =
    (toolbar && cssColorToArgb(getComputedStyle(toolbar).backgroundColor)) ??
    cssColorToArgb(getComputedStyle(document.body).backgroundColor);
  if (color !== null) bridge.setSystemBars(dark, color);
}
