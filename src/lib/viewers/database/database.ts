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
  columns: DatabaseColumn[];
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
