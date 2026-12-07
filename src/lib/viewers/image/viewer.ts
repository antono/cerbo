import { attachmentExtension, type ViewerPlugin } from '../registry.js';

/** Extensions the webview draws itself. */
export const IMAGE_EXTENSIONS = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp', 'avif', 'svg', 'bmp', 'ico']);

/** An image attachment, fitted to the window or at its own size. */
const image: ViewerPlugin = {
  id: 'image',
  label: 'Image',
  matches: (object) => IMAGE_EXTENSIONS.has(attachmentExtension(object)),
  load: () => import('./ImageViewer.svelte'),
};

export default image;
