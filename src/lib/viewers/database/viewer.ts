import type { ViewerPlugin } from '../registry.js';

/** Tables of a `Database` object (`schema.toml` + `tables/*.csv`), read-only. */
const database: ViewerPlugin = {
  id: 'database',
  label: 'Database',
  matches: (object) => object.objectType === 'Database',
  load: () => import('./DatabaseViewer.svelte'),
};

export default database;
