import { ListTree } from 'lucide-svelte';
import type { ObjectKind } from '../registry.js';

/**
 * A view: another sidebar tree over the vault. Made empty as "Untitled view",
 * made the active view, with its name ready to edit. Views live in the view
 * switcher, not in the folder tree.
 */
const view: ObjectKind = {
  id: 'view',
  label: 'View',
  icon: ListTree,
  order: 20,
  objectType: 'View',
  inTree: false,
  async create() {
    const { newView } = await import('#lib/stores.svelte.js');
    await newView();
  },
};

export default view;
