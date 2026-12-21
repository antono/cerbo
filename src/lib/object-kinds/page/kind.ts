import { FilePlus } from 'lucide-svelte';
import type { ObjectKind } from '../registry.js';
import { ALL_RIGHT_PANELS } from '../../right-panels.js';

/**
 * A note (a Markdown page), made at once as "Untitled" and opened with its
 * title selected. Its label is the Note type's (spec `object-types`).
 */
const page: ObjectKind = {
  id: 'page',
  label: 'Note',
  icon: FilePlus,
  order: 10,
  objectType: 'Note',
  inTree: true,
  actionId: 'page.new',
  // Every tab: attachments, links with similar notes, outline, agent, history.
  rightPanels: ALL_RIGHT_PANELS,
  async create({ path = '' } = {}) {
    const { newPage } = await import('#lib/stores.svelte.js');
    await newPage(path);
  },
};

export default page;
