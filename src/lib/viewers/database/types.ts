/**
 * Column types of a database in the UI (spec `database-editing`, "Column
 * types"): the same rules core applies when it refuses a value (design D4),
 * here to mark a field before it is sent and to mark stored cells that do not
 * fit. Both sides are tested against `core/tests/fixtures/database-values.json`.
 */
import { cerboUuid, type DatabaseColumn, type DatabaseData } from './database';

/** The column types, in the order the column dialog offers them. */
export const COLUMN_TYPES = ['string', 'number', 'bool', 'date', 'ref', 'page'] as const;
export type ColumnType = (typeof COLUMN_TYPES)[number];

/** What the column dialog calls each type. */
export const COLUMN_TYPE_LABELS: Record<ColumnType, string> = {
  string: 'Text',
  number: 'Number',
  bool: 'Yes / no',
  date: 'Date',
  ref: 'Row of a table',
  page: 'Page',
};

const NUMBER = /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/;
const DATE = /^(\d{4})-(\d{2})-(\d{2})$/;

/** Whether `value` has the form `type` asks for; empty fits every type. */
export function valueFits(type: string, value: string): boolean {
  if (value === '') return true;
  switch (type) {
    case 'number':
      return NUMBER.test(value);
    case 'bool':
      return value === 'true' || value === 'false';
    case 'date': {
      const m = DATE.exec(value);
      if (!m) return false;
      const [y, mo, d] = [Number(m[1]), Number(m[2]), Number(m[3])];
      const date = new Date(Date.UTC(y, mo - 1, d));
      return date.getUTCFullYear() === y && date.getUTCMonth() === mo - 1 && date.getUTCDate() === d;
    }
    case 'page':
      return /^cerbo:\/\/\//.test(value) && cerboUuid(value) !== null;
    default:
      return true;
  }
}

/** What a value of `type` must look like, as the messages say it. */
export function expectedValue(type: string): string {
  switch (type) {
    case 'number':
      return 'a number, such as 137 or -1.5e3';
    case 'bool':
      return 'true or false';
    case 'date':
      return 'a date as YYYY-MM-DD';
    case 'ref':
      return 'a row of the referenced table';
    case 'page':
      return 'a page of the vault';
    default:
      return 'any text';
  }
}

/** A page as cells see it. */
export interface PageRef {
  uuid: string;
  title: string;
}

/** How a cell is shown in the grid. */
export interface CellView {
  /** The text shown. */
  text: string;
  /** The value does not fit the column's type. */
  invalid: boolean;
  /** A `ref` or `page` cell whose row or page no longer exists. */
  missing: boolean;
  /** The object a `page` cell opens. */
  page?: string;
}

/** The label of row `id` of `table`: its first visible non-empty value. */
export function rowLabel(data: DatabaseData, table: string, id: string): string | null {
  const t = data.tables.find((x) => x.name === table);
  const r = t?.ids.indexOf(id) ?? -1;
  if (!t || r < 0) return null;
  return t.rows[r].find((v) => v !== '') ?? '(empty row)';
}

/** How `value` of `column` shows: its text, or what a `ref` / `page` points to. */
export function cellView(column: DatabaseColumn, value: string, data: DatabaseData, pages: readonly PageRef[]): CellView {
  if (value === '') return { text: '', invalid: false, missing: false };
  if (!valueFits(column.type, value)) return { text: value, invalid: true, missing: false };
  if (column.type === 'ref') {
    const label = column.ref ? rowLabel(data, column.ref, value) : null;
    return label === null ? { text: value, invalid: false, missing: true } : { text: label, invalid: false, missing: false };
  }
  if (column.type === 'page') {
    const uuid = cerboUuid(value)!;
    const page = pages.find((p) => p.uuid === uuid);
    return page
      ? { text: page.title, invalid: false, missing: false, page: uuid }
      : { text: value, invalid: false, missing: true };
  }
  return { text: value, invalid: false, missing: false };
}

/** The accessible name of a cell that is marked. */
export function cellNote(column: DatabaseColumn, view: CellView): string | null {
  if (view.invalid) return `does not fit: expected ${expectedValue(column.type)}`;
  if (view.missing) return column.type === 'page' ? 'page not found' : 'row not found';
  return null;
}

/** The rows of table `table` to choose from in a `ref` cell. */
export function refOptions(data: DatabaseData, table: string | undefined): { value: string; label: string }[] {
  const t = data.tables.find((x) => x.name === table);
  if (!t) return [];
  return t.ids.map((id, r) => ({ value: id, label: t.rows[r].find((v) => v !== '') ?? '(empty row)' }));
}

/** The pages to choose from in a `page` cell, as stored values. */
export function pageOptions(pages: readonly PageRef[]): { value: string; label: string }[] {
  return pages.map((p) => ({ value: `cerbo:///${p.uuid}`, label: p.title }));
}

/**
 * Why `value` cannot be saved in `column`, or null when it can: its form, and
 * for `ref` / `page` that the row or the page exists.
 */
export function refusal(column: DatabaseColumn, value: string, data: DatabaseData, pages: readonly PageRef[]): string | null {
  if (value === '') return null;
  const view = cellView(column, value, data, pages);
  return view.invalid || view.missing ? `${column.name}: expected ${expectedValue(column.type)}` : null;
}
