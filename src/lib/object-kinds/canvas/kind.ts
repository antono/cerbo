import { Waypoints } from 'lucide-svelte';
import type { ObjectKind } from '../registry.js';

/**
 * A canvas: a board of cards and edges (spec `canvas-object`). Made at once
 * as "Untitled canvas" with no cards, opened in its viewer with its title
 * ready to edit. Canvases live in the folder tree.
 */
const canvas: ObjectKind = {
  id: 'canvas',
  label: 'Canvas',
  icon: Waypoints,
  order: 27,
  objectType: 'Canvas',
  inTree: true,
  // No attachments or outline: a canvas has neither. Links show the objects
  // that link to it, History its commits, Agent the chat about it.
  rightPanels: ['links', 'agent', 'history'],
  async create({ path = '' } = {}) {
    const { newCanvas } = await import('#lib/stores.svelte.js');
    await newCanvas(path);
  },
};

export default canvas;
