import type { ViewerPlugin } from '../registry.js';

/** The board of a `Canvas` object (`canvas.json`, JSON Canvas 1.0). */
const canvas: ViewerPlugin = {
  id: 'canvas',
  label: 'Canvas',
  editable: true,
  matches: (object) => object.objectType === 'Canvas',
  load: () => import('./CanvasViewer.svelte'),
};

export default canvas;
