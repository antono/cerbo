/**
 * What the column dialog edits (spec `database-editing`, "Columns", "Enum
 * cells and options", "Column meaning in the column dialog"), and the edits it
 * sends, apart from the component so they can be tested.
 */
import type { DatabaseColumn, DatabaseEdit, DatabaseOption } from './database';
import { CLASS_TYPES, MULTIPLE_TYPES } from './types';

/** One line of the options editor. */
export interface OptionRow {
  /** Unique in the editor, for keyed lists. */
  key: number;
  /** The option's value when the dialog opened; null for a row added here. */
  orig: string | null;
  value: string;
  iri: string;
}

/** The column as the dialog has it. */
export interface ColumnDraft {
  name: string;
  type: string;
  ref?: string;
  multiple: boolean;
  unit: string;
  unitIri: string;
  property: string;
  class: string;
  /** Without blank rows, trimmed. */
  options: DatabaseOption[];
  /** Options whose value changed; the cells that hold them are rewritten. */
  renames: { from: string; to: string }[];
}

/** The editor's rows for a column's options. */
export function optionRows(options: readonly DatabaseOption[] | undefined): OptionRow[] {
  return (options ?? []).map((o, key) => ({ key, orig: o.value, value: o.value, iri: o.iri ?? '' }));
}

/** Why the rows cannot be saved as options, or null. Blank rows are ignored. */
export function optionProblem(rows: readonly OptionRow[]): string | null {
  const seen = new Set<string>();
  for (const r of rows) {
    const value = r.value.trim();
    if (value === '') {
      if (r.iri.trim() !== '') return 'an option needs a value';
      continue;
    }
    if (seen.has(value)) return `duplicate option "${value}"`;
    seen.add(value);
  }
  return null;
}

/** The options the rows stand for and the renames among them. */
export function draftOptions(rows: readonly OptionRow[]): Pick<ColumnDraft, 'options' | 'renames'> {
  const options: DatabaseOption[] = [];
  const renames: { from: string; to: string }[] = [];
  for (const r of rows) {
    const value = r.value.trim();
    if (value === '') continue;
    const iri = r.iri.trim();
    options.push(iri === '' ? { value } : { value, iri });
    if (r.orig !== null && r.orig !== value) renames.push({ from: r.orig, to: value });
  }
  return { options, renames };
}

/** Whether the draft says anything `addColumn` cannot: the extra attributes need an `updateColumn`. */
export function needsUpdate(d: ColumnDraft): boolean {
  return d.multiple || d.unit !== '' || d.unitIri !== '' || d.property !== '' || d.class !== '' || d.options.length > 0;
}

/** The `updateColumn` edit that gives `column` the draft's type and attributes; what does not apply to the type is cleared. */
export function updateColumnEdit(table: string, column: string, d: ColumnDraft): DatabaseEdit {
  const number = d.type === 'number';
  return {
    kind: 'updateColumn',
    table,
    column,
    type: d.type,
    ref: d.type === 'ref' ? d.ref : undefined,
    multiple: MULTIPLE_TYPES.includes(d.type) ? d.multiple : false,
    unit: number ? d.unit.trim() : '',
    unitIri: number ? d.unitIri.trim() : '',
    property: d.property.trim(),
    class: CLASS_TYPES.includes(d.type) ? d.class.trim() : '',
    options: d.type === 'enum' ? d.options : [],
  };
}

/** The edits that add the draft's column: `addColumn`, then `updateColumn` for the rest. */
export function addColumnEdits(table: string, d: ColumnDraft): DatabaseEdit[] {
  const edits: DatabaseEdit[] = [{ kind: 'addColumn', table, name: d.name, type: d.type, ref: d.type === 'ref' ? d.ref : undefined }];
  if (needsUpdate(d)) edits.push(updateColumnEdit(table, d.name, d));
  return edits;
}

/** A draft that holds what `column` has now. */
export function draftOf(column: Partial<DatabaseColumn> & { name: string }): ColumnDraft {
  return {
    name: column.name,
    type: column.type ?? 'string',
    ref: column.ref,
    multiple: column.multiple ?? false,
    unit: column.unit ?? '',
    unitIri: column.unit_iri ?? '',
    property: column.property ?? '',
    class: column.class ?? '',
    options: [...(column.options ?? [])],
    renames: [],
  };
}
