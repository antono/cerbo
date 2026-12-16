import { FilePlus } from 'lucide-svelte';
import type { ObjectKind } from '../registry.js';

/** A Markdown page, made at once as "Untitled" and opened with its title selected. */
const page: ObjectKind = {
  id: 'page',
  label: 'Page',
  icon: FilePlus,
  order: 10,
  objectType: 'Product',
  inTree: true,
  actionId: 'page.new',
  async create({ path = '' } = {}) {
    const { newPage } = await import('#lib/stores.svelte.js');
    await newPage(path);
  },
};

export default page;
