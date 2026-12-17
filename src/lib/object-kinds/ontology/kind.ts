import { BookA } from 'lucide-svelte';
import type { ObjectKind } from '../registry.js';

/**
 * An ontology: a vocabulary of classes and properties (spec
 * `ontology-viewer`), shown in its viewer. Ontologies are imported or made by
 * an agent, so there is no New entry. They live in the folder tree.
 */
const ontology: ObjectKind = {
  id: 'ontology',
  label: 'Ontology',
  icon: BookA,
  order: 40,
  objectType: 'Ontology',
  inTree: true,
  // No attachments or outline: an ontology has neither. Links show the pages
  // that link to it, History its commits, Agent the chat about it.
  rightPanels: ['links', 'agent', 'history'],
};

export default ontology;
