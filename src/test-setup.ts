/**
 * Unit tests run without core: they get its object type table here
 * (`ObjectType::table()` in `core/src/object.rs`; spec `object-types`).
 * `object-types.test.ts` checks it against core's own test.
 */
import { setObjectTypes } from '#lib/object-types.js';

setObjectTypes([
  { type: 'Note', label: 'Note', plural: 'Notes', diffable: true },
  { type: 'Memory', label: 'Agent memory', plural: 'Agent memories', diffable: true },
  { type: 'Database', label: 'Database', plural: 'Databases', diffable: true },
  { type: 'Canvas', label: 'Canvas', plural: 'Canvases', diffable: true },
  { type: 'Ontology', label: 'Ontology', plural: 'Ontologies', diffable: true },
  { type: 'View', label: 'View', plural: 'Views', diffable: true },
  { type: 'Attachment', label: 'Attachment', plural: 'Attachments', diffable: false },
]);
