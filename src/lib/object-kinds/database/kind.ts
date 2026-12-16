import { Database } from 'lucide-svelte';
import type { ObjectKind } from '../registry.js';

/**
 * A database: tables of rows (spec `database-editing`). Made at once as
 * "Untitled database" with one table, opened in its viewer with its title
 * ready to edit. Databases live in the folder tree.
 */
const database: ObjectKind = {
  id: 'database',
  label: 'Database',
  icon: Database,
  order: 25,
  objectType: 'Database',
  inTree: true,
  // No attachments or outline: a database has neither. Links show the pages
  // that link to it, History its commits, Agent the chat about it.
  rightPanels: ['links', 'agent', 'history'],
  async create({ path = '' } = {}) {
    const { newDatabase } = await import('#lib/stores.svelte.js');
    await newDatabase(path);
  },
};

export default database;
