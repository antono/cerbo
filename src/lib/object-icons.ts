/**
 * The icon and spoken type name of a tree row (spec `object-tree`, "Object
 * rows"). An attachment is named and drawn by the viewer that shows it, as
 * the toolbar title names it (`object-label.ts`).
 */
import { BookA, Brain, Database, FileImage, FileText, Globe, Paperclip, type FilePlus } from 'lucide-svelte';
import { objectTypeLabel } from './object-label';
import { viewerFor } from './viewers/registry';

export type RowIcon = typeof FilePlus;

const BY_TYPE: Record<string, RowIcon> = {
  Product: FileText,
  Source: Globe,
  Ontology: BookA,
  Database,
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
  const type = object.objectType ?? 'Product';
  if (type === 'Attachment') {
    const viewer = viewerFor({ ...object, objectType: type });
    return (viewer && BY_VIEWER[viewer.id]) ?? BY_TYPE.Attachment;
  }
  return BY_TYPE[type] ?? FileText;
}

/** The type a row names to assistive technology: "Note", "Image", "Database"… */
export function rowTypeLabel(object: RowObject): string {
  return objectTypeLabel({ ...object, objectType: object.objectType ?? 'Product' });
}

/** The filter's name of an object type: "Notes", "Attachments"… */
export function typeFilterLabel(type: string): string {
  return FILTER_LABELS[type] ?? type;
}

const FILTER_LABELS: Record<string, string> = {
  Product: 'Notes',
  Source: 'Web pages',
  Ontology: 'Ontologies',
  Database: 'Databases',
  Memory: 'Agent memories',
  Attachment: 'Attachments',
};
