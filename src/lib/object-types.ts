/**
 * The object types (spec `object-types`), as core defines them: each type's
 * label, its plural and whether it can be shown as a diff. The window keeps
 * no copy of the table: it asks core once (`object_types`) and reads it
 * through these functions.
 */

export interface ObjectTypeInfo {
  /** The JSON name: `Note`, `Database`, `Attachment`, ... */
  type: string;
  label: string;
  plural: string;
  diffable: boolean;
}

/** One text file of an object, before and after a change. */
export interface DiffFile {
  /** Relative to the object's folder: `page.md`, `tables/Tasks.csv`. */
  path: string;
  before: string;
  after: string;
  /** Too large to show: no texts. */
  tooLarge?: boolean;
}

/** Older names of a type, as stored settings and old feeds may still say. */
const OLD_NAMES: Record<string, string> = { Product: 'Note', Source: 'Note' };

let table: ObjectTypeInfo[] = [];

/** The type an older name stands for (`Product` is `Note`); others as given. */
export function currentType(type: string): string {
  return OLD_NAMES[type] ?? type;
}

/** Set the table: from core at start-up, or a test's own. */
export function setObjectTypes(types: ObjectTypeInfo[]): void {
  table = types;
}

/** Every type, in the table's order. */
export function objectTypes(): readonly ObjectTypeInfo[] {
  return table;
}

export function typeInfo(type: string): ObjectTypeInfo | null {
  const name = currentType(type);
  return table.find((t) => t.type === name) ?? null;
}

/** Whether objects of `type` can be shown as a diff; an unknown type cannot. */
export function isDiffable(type: string): boolean {
  return typeInfo(type)?.diffable ?? false;
}

/** The name people see for `type`, or the type itself when unknown. */
export function typeLabel(type: string): string {
  return typeInfo(type)?.label ?? type;
}

/** The name of several objects of `type`. */
export function typePlural(type: string): string {
  return typeInfo(type)?.plural ?? type;
}

/** Read the table from core. */
export async function loadObjectTypes(): Promise<void> {
  const { invoke } = await import('@tauri-apps/api/core');
  setObjectTypes(await invoke<ObjectTypeInfo[]>('object_types'));
}

/**
 * The heading of a file in a diff of several: a database table's name for
 * `tables/<name>.csv`, else the file name.
 */
export function fileHeading(path: string): string {
  const table = /^tables\/(.+)\.csv$/.exec(path);
  return table ? table[1] : path;
}
