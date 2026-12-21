/**
 * The name of an object's type as the window shows it (the toolbar title):
 * "Note", "Database", "PDF", … An attachment is named by the viewer that
 * shows it ("Image", "PDF") or "File" when none does.
 */
import { viewerFor, type ViewedObject } from './viewers/registry';
import { currentType, typeLabel } from './object-types';

/** The name of `object`'s type: its label in core's table (spec `object-types`). */
export function objectTypeLabel(object: ViewedObject): string {
  if (currentType(object.objectType) === 'Attachment') return viewerFor(object)?.label ?? 'File';
  return typeLabel(object.objectType);
}
