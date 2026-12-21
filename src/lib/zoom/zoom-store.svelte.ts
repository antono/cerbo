/**
 * What the fullscreen viewer shows (spec `visual-zoom`). Surfaces call
 * `openZoom`; `ZoomViewer.svelte`, mounted once in the root layout, shows it.
 */

export type ZoomContent =
  | { kind: 'image'; src: string; alt: string }
  /** A drawn diagram's SVG markup and its own size (from its `viewBox`). */
  | { kind: 'svg'; markup: string; w: number; h: number; alt: string };

export const zoom = $state<{ content: ZoomContent | null }>({ content: null });

export function openZoom(content: ZoomContent) {
  zoom.content = content;
}

export function closeZoom() {
  zoom.content = null;
}
