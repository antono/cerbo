/** A database as `database_read` returns it. */
export interface DatabaseColumn {
  name: string;
  /** `string`, `number`, `bool`, `date`, `ref` or `page`. */
  type: string;
  /** The table a `ref` column points to. */
  ref?: string;
}

export interface DatabaseTable {
  name: string;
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
  | { kind: 'deleteColumn'; table: string; column: string }
  | { kind: 'addRow'; table: string; cells?: Record<string, string> }
  | { kind: 'updateRow'; table: string; id: string; cells: Record<string, string> }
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
