/**
 * The icon and spoken type name of a tree row (spec `object-tree`, "Object
 * rows"). An attachment is named and drawn by the viewer that shows it, as
 * the toolbar title names it (`object-label.ts`).
 */
import { BookA, Brain, Database, FileImage, FileText, ListTree, Paperclip, Waypoints, type FilePlus } from 'lucide-svelte';
import { objectTypeLabel } from './object-label';
import { currentType, typePlural } from './object-types';
import { viewerFor } from './viewers/registry';

export type RowIcon = typeof FilePlus;

const BY_TYPE: Record<string, RowIcon> = {
  Note: FileText,
  Ontology: BookA,
  View: ListTree,
  Database,
  Canvas: Waypoints,
  Memory: Brain,
  Attachment: Paperclip,
};

const BY_VIEWER: Record<string, RowIcon> = {
  image: FileImage,
  pdf: FileText,
};

export interface RowObject {
  uuid: string;
  title: string;
  /** Absent for a note. */
  objectType?: string;
  file?: string | null;
}

/** The icon of a row's object. */
export function rowIcon(object: RowObject): RowIcon {
  const type = currentType(object.objectType ?? 'Note');
  if (type === 'Attachment') {
    const viewer = viewerFor({ ...object, objectType: type });
    return (viewer && BY_VIEWER[viewer.id]) ?? BY_TYPE.Attachment;
  }
  return BY_TYPE[type] ?? FileText;
}

/** The type a row names to assistive technology: "Note", "Image", "Database"… */
export function rowTypeLabel(object: RowObject): string {
  return objectTypeLabel({ ...object, objectType: object.objectType ?? 'Note' });
}

/** The filter's name of an object type, its plural in core's table: "Notes", "Attachments"… */
export function typeFilterLabel(type: string): string {
  return typePlural(type);
}
