import { FolderPlus } from 'lucide-svelte';
import type { ObjectKind } from '../registry.js';

/** A folder of the tree. The only kind that asks first: the New folder dialog takes its name. */
const folder: ObjectKind = {
  id: 'folder',
  label: 'Folder',
  icon: FolderPlus,
  order: 30,
  inTree: true,
  actionId: 'folder.new',
  async create({ path = '' } = {}) {
    const { triggerNewFolder } = await import('#lib/stores.svelte.js');
    triggerNewFolder(path);
  },
};

export default folder;
