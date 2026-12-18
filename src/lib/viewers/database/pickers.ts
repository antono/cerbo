/**
 * What the pickers of a cell offer (spec `database-editing`, "Ref and page
 * cells", "Multiple values"): the choices of a `ref`, `page`, `enum` or `file`
 * column and what an editor needs to know about the vault around the database.
 */
import type { DatabaseColumn, DatabaseData } from './database';
import type { ClassPagesInfo } from './class-pages';
import { pageOptions, refOptions, type CellContext, type PageRef } from './types';

/** What a cell editor needs to know about the vault around the database. */
export interface CellEnv {
  data: DatabaseData;
  /** The database's own uuid: a file added from a cell lands in its folder. */
  dbUuid: string;
  pages: readonly PageRef[];
  /** The attachments of the vault; `title` is the file name. */
  files: readonly PageRef[];
  /** Pages of a class by class name, as far as they are loaded. */
  classPages: Readonly<Record<string, ClassPagesInfo | undefined>>;
}

/** What `cellView` looks up outside the database. */
export function contextOf(env: Pick<CellEnv, 'files' | 'classPages'>): CellContext {
  return {
    files: env.files,
    inClass: (cls, uuid) => {
      const info = env.classPages[cls];
      return info?.filtered ? info.uuids.includes(uuid) : null;
    },
  };
}

/** A row after a picker's options that does something instead of choosing a value. */
export interface PickerExtra {
  key: string;
  label: string;
  run: () => void | Promise<void>;
}

/** The types chosen from a list in a picker, not typed. */
export const PICKER_TYPES: readonly string[] = ['ref', 'page', 'enum', 'file'];

/** The choices of a picker cell: rows, pages (narrowed to the class), options or attachments. */
export function pickerOptions(column: DatabaseColumn, env: CellEnv): { value: string; label: string }[] {
  switch (column.type) {
    case 'ref':
      return refOptions(env.data, column.ref);
    case 'enum':
      return (column.options ?? []).map((o) => ({ value: o.value, label: o.value }));
    case 'file':
      return pageOptions(env.files);
    case 'page': {
      const info = column.class ? env.classPages[column.class] : undefined;
      return pageOptions(info?.filtered ? env.pages.filter((p) => info.uuids.includes(p.uuid)) : env.pages);
    }
    default:
      return [];
  }
}

/** The values of a multiple cell as stored: one per line. */
export function joinValues(values: readonly string[]): string {
  return values.join('\n');
}

/** `values` with the one at `index` moved by `by` places (kept in range). */
export function moved<T>(values: readonly T[], index: number, by: number): T[] {
  const to = index + by;
  if (index < 0 || index >= values.length || to < 0 || to >= values.length) return [...values];
  const out = [...values];
  const [item] = out.splice(index, 1);
  out.splice(to, 0, item);
  return out;
}
