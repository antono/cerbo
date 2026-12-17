import type { ViewerPlugin } from '../registry.js';

/** The classes and properties of an `Ontology` object, as a tree and as a schema. */
const ontology: ViewerPlugin = {
  id: 'ontology',
  label: 'Ontology',
  matches: (object) => object.objectType === 'Ontology',
  load: () => import('./OntologyViewer.svelte'),
};

export default ontology;
