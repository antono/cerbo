/** A database as `database_read` returns it. */
export interface DatabaseColumn {
  name: string;
  /** One of `COLUMN_TYPES` (`./types`). */
  type: string;
  /** The table a `ref` column points to. */
  ref?: string;
  /** A cell holds several values, one per line (`enum`, `ref`, `page`, `file`). */
  multiple?: boolean;
  /** The symbol shown after a `number` value. */
  unit?: string;
  /** The unit's IRI, as a prefixed name or `<IRI>`. */
  unit_iri?: string;
  /** What the column means, as a prefixed name or `<IRI>`. */
  property?: string;
  /** What the column's values are, as a prefixed name or `<IRI>`. */
  class?: string;
  /** The choices of an `enum` column, in order. */
  options?: DatabaseOption[];
}

/** One option of an `enum` column. */
export interface DatabaseOption {
  value: string;
  /** The individual the option stands for, as a prefixed name or `<IRI>`. */
  iri?: string;
}

export interface DatabaseTable {
  name: string;
  /** What each row is, as a prefixed name or `<IRI>`. */
  class?: string;
  /** The visible columns: never the `id` column. */
  columns: DatabaseColumn[];
  /** The id of each row, in the order of `rows`; '' while the table has no ids. */
  ids: string[];
  /** Cells in the order of `columns`. */
  rows: string[][];
}

export interface DatabaseData {
  uuid: string;
  title: string;
  tables: DatabaseTable[];
  /** Semantic names that do not resolve, one message each. */
  warnings?: string[];
}

const CERBO_LINK = /^cerbo:\/\/\/([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$/i;

/** The object id of a `cerbo:///<uuid>` cell, or null for anything else. */
export function cerboUuid(cell: string): string | null {
  return CERBO_LINK.exec(cell.trim())?.[1].toLowerCase() ?? null;
}

/** One change to a database, as `database_edit` takes it (core `DatabaseEdit`). */
export type DatabaseEdit =
  | { kind: 'addTable' }
  | { kind: 'renameTable'; table: string; name: string }
  | { kind: 'deleteTable'; table: string }
  | { kind: 'addColumn'; table: string; name: string; type: string; ref?: string }
  | { kind: 'renameColumn'; table: string; column: string; name: string }
  | { kind: 'setColumnType'; table: string; column: string; type: string; ref?: string }
  | {
      kind: 'updateColumn';
      table: string;
      column: string;
      type?: string;
      ref?: string;
      multiple?: boolean;
      /** An empty `unit`, `unitIri`, `property` or `class` clears it. */
      unit?: string;
      unitIri?: string;
      property?: string;
      class?: string;
      /** Replaces the whole list. */
      options?: DatabaseOption[];
    }
  | { kind: 'renameOption'; table: string; column: string; option: string; name: string }
  | { kind: 'setTableClass'; table: string; class?: string }
  | { kind: 'deleteColumn'; table: string; column: string }
  | { kind: 'addRow'; table: string; cells?: Record<string, string | string[]> }
  | { kind: 'updateRow'; table: string; id: string; cells: Record<string, string | string[]> }
  | { kind: 'deleteRow'; table: string; id: string }
  | { kind: 'assignIds'; table: string };

/** What `database_edit` returns. */
export interface EditResult {
  database: DatabaseData;
  /** The id of the row `addRow` made. */
  rowId?: string;
  /** The name of the table `addTable` made. */
  table?: string;
}
