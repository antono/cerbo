/**
 * Column types of a database in the UI (spec `database-editing`, "Column
 * types"): the same rules core applies when it refuses a value (design D4),
 * here to mark a field before it is sent and to mark stored cells that do not
 * fit. Both sides are tested against `core/tests/fixtures/database-values.json`.
 */
import { cerboUuid, type DatabaseColumn, type DatabaseData } from './database';
import { datetimeDisplay, durationWords, linkOf, withUnit } from './cells';

/** The column types, in the order the column dialog offers them. */
export const COLUMN_TYPES = [
  'string',
  'number',
  'bool',
  'date',
  'datetime',
  'duration',
  'url',
  'email',
  'enum',
  'ref',
  'page',
  'file',
] as const;
export type ColumnType = (typeof COLUMN_TYPES)[number];

/** What the column dialog calls each type. */
export const COLUMN_TYPE_LABELS: Record<ColumnType, string> = {
  string: 'Text',
  number: 'Number',
  bool: 'Yes / no',
  date: 'Date',
  datetime: 'Date and time',
  duration: 'Duration',
  url: 'URL',
  email: 'Email',
  enum: 'Choice',
  ref: 'Row of a table',
  page: 'Page',
  file: 'File',
};

/** The types whose cell may hold several values, one per line. */
export const MULTIPLE_TYPES: readonly string[] = ['enum', 'ref', 'page', 'file'];

/** The types whose values have a `class`. */
export const CLASS_TYPES: readonly string[] = ['enum', 'ref', 'page', 'file'];

const NUMBER = /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/;
const DATE = /^(\d{4})-(\d{2})-(\d{2})$/;
const DATETIME = /^([0-9]{4}-[0-9]{2}-[0-9]{2})T([0-9]{2}):([0-9]{2})(?::([0-9]{2})(?:\.[0-9]+)?)?(?:Z|[+-]([0-9]{2}):([0-9]{2}))?$/;
const DURATION =
  /^P(?:[0-9]+Y)?(?:[0-9]+M)?(?:[0-9]+W)?(?:[0-9]+D)?(?:T(?:[0-9]+H)?(?:[0-9]+M)?(?:[0-9]+(?:\.[0-9]+)?S)?)?$/;
const URL_FORM = /^[A-Za-z][A-Za-z0-9+.-]*:[^\s]+$/;

/** A `YYYY-MM-DD` string that is a real calendar date. */
function realDate(value: string): boolean {
  const m = DATE.exec(value);
  if (!m) return false;
  const [y, mo, d] = [Number(m[1]), Number(m[2]), Number(m[3])];
  const date = new Date(Date.UTC(y, mo - 1, d));
  return date.getUTCFullYear() === y && date.getUTCMonth() === mo - 1 && date.getUTCDate() === d;
}

function datetimeFits(value: string): boolean {
  const m = DATETIME.exec(value);
  if (!m) return false;
  const num = (i: number) => (m[i] === undefined ? 0 : Number(m[i]));
  return realDate(m[1]) && num(2) < 24 && num(3) < 60 && num(4) < 60 && num(5) < 24 && num(6) < 60;
}

function emailFits(value: string): boolean {
  const at = value.indexOf('@');
  if (at < 0) return false;
  const [local, domain] = [value.slice(0, at), value.slice(at + 1)];
  return local !== '' && !domain.includes('@') && domain.includes('.') && !/\s/.test(value);
}

/** Whether `value` has the form `type` asks for; empty fits every type. */
export function valueFits(type: string, value: string): boolean {
  if (value === '') return true;
  switch (type) {
    case 'number':
      return NUMBER.test(value);
    case 'bool':
      return value === 'true' || value === 'false';
    case 'date':
      return realDate(value);
    case 'datetime':
      return datetimeFits(value);
    case 'duration':
      return DURATION.test(value) && value !== 'P' && !value.endsWith('T');
    case 'url':
      return URL_FORM.test(value);
    case 'email':
      return emailFits(value);
    case 'page':
    case 'file':
      return /^cerbo:\/\/\//.test(value) && cerboUuid(value) !== null;
    default:
      return true;
  }
}

/** The shape of a column the value rules need. */
export type ColumnShape = Pick<DatabaseColumn, 'type' | 'multiple' | 'options'>;

/** The values of a cell: one, or the lines of a `multiple` column; none when empty. */
export function cellValues(column: Pick<DatabaseColumn, 'multiple'>, cell: string): string[] {
  if (cell === '') return [];
  return column.multiple ? cell.split('\n') : [cell];
}

/**
 * Whether `value` may be stored in `column` as far as the column alone can
 * tell: each value's form, an `enum` value among the options, and in a
 * `multiple` column no empty line and no repeat. Empty fits.
 */
export function columnFits(column: ColumnShape, value: string): boolean {
  if (value === '') return true;
  const one = (v: string) =>
    column.type === 'enum' ? (column.options ?? []).some((o) => o.value === v) : valueFits(column.type, v);
  if (!column.multiple) return one(value);
  const seen = new Set<string>();
  return value.split('\n').every((v) => v !== '' && one(v) && !seen.has(v) && !!seen.add(v));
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
    case 'datetime':
      return 'a date and time such as 2026-12-18T09:30 or 2026-12-18T09:30:00+01:00';
    case 'duration':
      return 'an ISO 8601 duration such as PT2H30M or P1Y2M10D';
    case 'url':
      return 'an absolute URL such as https://example.org';
    case 'email':
      return 'an email address such as name@example.org';
    case 'enum':
      return "one of the column's options";
    case 'ref':
      return 'a row of the referenced table';
    case 'page':
      return 'a page of the vault';
    case 'file':
      return 'an attachment of the vault';
    default:
      return 'any text';
  }
}

/** A page as cells see it. */
export interface PageRef {
  uuid: string;
  title: string;
}

/** What `cellView` looks up outside the database. */
export interface CellContext {
  /** The attachments of the vault; without them a `file` cell is not checked for existence. */
  files?: readonly PageRef[];
  /** Whether page `uuid` is of class `cls` or a subclass; null when that is not known. */
  inClass?: (cls: string, uuid: string) => boolean | null;
}

/** How a cell is shown in the grid. */
export interface CellView {
  /** The text shown. */
  text: string;
  /** The value does not fit the column's type. */
  invalid: boolean;
  /** A `ref`, `page` or `file` cell whose row, page or attachment no longer exists. */
  missing: boolean;
  /** The object a `page` cell opens. */
  page?: string;
  /** The link a `url` or `email` cell opens. */
  href?: string;
  /** A `page` cell whose page is not of the column's class (it can still be saved). */
  notOfClass?: boolean;
  /** The values of a `multiple` cell, each shown as it would alone. */
  items?: CellView[];
}

/** The label of row `id` of `table`: its first visible non-empty value. */
export function rowLabel(data: DatabaseData, table: string, id: string): string | null {
  const t = data.tables.find((x) => x.name === table);
  const r = t?.ids.indexOf(id) ?? -1;
  if (!t || r < 0) return null;
  return t.rows[r].find((v) => v !== '') ?? '(empty row)';
}

/**
 * How `value` of `column` shows: its text (a number with its unit, a date in
 * local time, a duration in words), or what a `ref`, `page` or `file` points
 * to.
 */
export function cellView(
  column: DatabaseColumn,
  value: string,
  data: DatabaseData,
  pages: readonly PageRef[],
  context: CellContext = {},
): CellView {
  if (value === '') return { text: '', invalid: false, missing: false };
  if (!columnFits(column, value)) return { text: value, invalid: true, missing: false };
  if (column.multiple) {
    const items = cellValues(column, value).map((v) => cellView({ ...column, multiple: false }, v, data, pages, context));
    return {
      text: items.map((p) => p.text).join(', '),
      invalid: false,
      missing: items.some((p) => p.missing),
      notOfClass: items.some((p) => p.notOfClass) || undefined,
      items,
    };
  }
  switch (column.type) {
    case 'ref': {
      const label = column.ref ? rowLabel(data, column.ref, value) : null;
      return label === null ? { text: value, invalid: false, missing: true } : { text: label, invalid: false, missing: false };
    }
    case 'page': {
      const uuid = cerboUuid(value)!;
      const page = pages.find((p) => p.uuid === uuid);
      if (!page) return { text: value, invalid: false, missing: true };
      const notOfClass = column.class ? context.inClass?.(column.class, uuid) === false : false;
      return { text: page.title, invalid: false, missing: false, page: uuid, notOfClass: notOfClass || undefined };
    }
    case 'file': {
      const uuid = cerboUuid(value)!;
      const file = context.files?.find((f) => f.uuid === uuid);
      if (context.files && !file) return { text: value, invalid: false, missing: true };
      return { text: file?.title ?? value, invalid: false, missing: false };
    }
    case 'number':
      return { text: withUnit(value, column.unit), invalid: false, missing: false };
    case 'datetime':
      return { text: datetimeDisplay(value), invalid: false, missing: false };
    case 'duration':
      return { text: durationWords(value), invalid: false, missing: false };
    case 'url':
    case 'email':
      return { text: value, invalid: false, missing: false, href: linkOf(column.type, value) ?? undefined };
    default:
      return { text: value, invalid: false, missing: false };
  }
}

/** The accessible name of a cell that is marked. */
export function cellNote(column: DatabaseColumn, view: CellView): string | null {
  if (view.invalid) return `does not fit: expected ${expectedValue(column.type)}`;
  if (view.missing) {
    return column.type === 'page' ? 'page not found' : column.type === 'file' ? 'attachment not found' : 'row not found';
  }
  if (view.notOfClass) return `not a ${column.class}`;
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
export function refusal(
  column: DatabaseColumn,
  value: string,
  data: DatabaseData,
  pages: readonly PageRef[],
  context: CellContext = {},
): string | null {
  if (value === '') return null;
  const view = cellView(column, value, data, pages, context);
  return view.invalid || view.missing ? `${column.name}: expected ${expectedValue(column.type)}` : null;
}
