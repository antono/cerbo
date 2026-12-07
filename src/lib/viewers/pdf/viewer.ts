import { attachmentExtension, type ViewerPlugin } from '../registry.js';

/**
 * A PDF attachment, drawn by pdf.js (the Linux webview has no PDF viewer of
 * its own). pdf.js is loaded only when the first PDF is opened.
 */
const pdf: ViewerPlugin = {
  id: 'pdf',
  label: 'PDF',
  matches: (object) => attachmentExtension(object) === 'pdf',
  load: () => import('./PdfViewer.svelte'),
};

export default pdf;
