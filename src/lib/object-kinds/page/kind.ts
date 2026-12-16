import { FilePlus } from 'lucide-svelte';
import type { ObjectKind } from '../registry.js';
import { ALL_RIGHT_PANELS } from '../../right-panels.js';

/** A Markdown page, made at once as "Untitled" and opened with its title selected. */
const page: ObjectKind = {
  id: 'page',
  label: 'Page',
  icon: FilePlus,
  order: 10,
  objectType: 'Product',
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
