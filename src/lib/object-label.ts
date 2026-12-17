/**
 * The name of an object's type as the window shows it (the toolbar title):
 * "Note", "Database", "PDF", … An attachment is named by the viewer that
 * shows it ("Image", "PDF") or "File" when none does.
 */
import { viewerFor, type ViewedObject } from './viewers/registry';

const BY_TYPE: Record<string, string> = {
  Product: 'Note',
  Source: 'Web page',
  Ontology: 'Ontology',
  View: 'View',
  Database: 'Database',
  Memory: 'Agent memory',
  Attachment: 'File',
};

export function objectTypeLabel(object: ViewedObject): string {
  if (object.objectType === 'Attachment') return viewerFor(object)?.label ?? BY_TYPE.Attachment;
  return BY_TYPE[object.objectType] ?? object.objectType;
}
