/**
 * Keyboard and editing logic of the database grid (spec `database-editing`,
 * "Editing in the grid"), apart from the component so it can be tested.
 */
import type { DatabaseData, DatabaseEdit, DatabaseTable } from './database';

/** A cell of the visible grid: row and column positions. */
export interface Cell {
  row: number;
  col: number;
}

/** What a key does to a selected cell that is not being edited. */
export type GridKeyAction =
  | { kind: 'move'; to: Cell }
  | { kind: 'edit'; initial?: string }
  | { kind: 'toggle' }
  | { kind: 'none' };

export interface KeyInfo {
  key: string;
  shift?: boolean;
  ctrl?: boolean;
  meta?: boolean;
  alt?: boolean;
}

/** The cell after `at` (Tab), or before it with `backwards` (Shift+Tab), across rows; null past either end. */
export function nextCell(at: Cell, rows: number, cols: number, backwards = false): Cell | null {
  const index = at.row * cols + at.col + (backwards ? -1 : 1);
  if (cols === 0 || index < 0 || index >= rows * cols) return null;
  return { row: Math.floor(index / cols), col: index % cols };
}

/** The types edited in a picker or a date field: a typed character has no text field to start. */
const PICKED_TYPES = ['ref', 'page', 'enum', 'file', 'datetime'];

/** What `key` does on cell `at` of a grid of `rows` × `cols` whose column there is of `type`. */
export function gridKey(k: KeyInfo, at: Cell, rows: number, cols: number, type: string): GridKeyAction {
  const clamp = (row: number, col: number): GridKeyAction => ({
    kind: 'move',
    to: { row: Math.max(0, Math.min(rows - 1, row)), col: Math.max(0, Math.min(cols - 1, col)) },
  });
  switch (k.key) {
    case 'ArrowUp':
      return clamp(at.row - 1, at.col);
    case 'ArrowDown':
      return clamp(at.row + 1, at.col);
    case 'ArrowLeft':
      return clamp(at.row, at.col - 1);
    case 'ArrowRight':
      return clamp(at.row, at.col + 1);
    case 'Home':
      return clamp(at.row, 0);
    case 'End':
      return clamp(at.row, cols - 1);
    case 'Tab': {
      const to = nextCell(at, rows, cols, k.shift);
      return to ? { kind: 'move', to } : { kind: 'none' };
    }
    case 'Enter':
    case 'F2':
      return type === 'bool' ? { kind: 'toggle' } : { kind: 'edit' };
    case ' ':
      if (type === 'bool') return { kind: 'toggle' };
      break;
  }
  // Typing a character starts editing with it, as in a spreadsheet.
  if (k.key.length === 1 && !k.ctrl && !k.meta && !k.alt && type !== 'bool') {
    return PICKED_TYPES.includes(type) ? { kind: 'edit' } : { kind: 'edit', initial: k.key };
  }
  return { kind: 'none' };
}

/** The value a `bool` cell takes when toggled. */
export function toggled(value: string): string {
  return value === 'true' ? 'false' : 'true';
}

/** Whether `table` needs ids before a row can be edited (a hand-written table). */
export function needsIds(table: DatabaseTable): boolean {
  return table.ids.some((id) => id === '');
}

/** The edit that saves `value` in cell (`row`, `col`) of `table`. */
export function cellEdit(table: DatabaseTable, row: number, col: number, value: string): DatabaseEdit {
  return { kind: 'updateRow', table: table.name, id: table.ids[row], cells: { [table.columns[col].name]: value } };
}

/** The edit that saves a row form: only the cells that changed. Null when nothing changed. */
export function formEdit(table: DatabaseTable, row: number | null, values: string[]): DatabaseEdit | null {
  const cells: Record<string, string> = {};
  table.columns.forEach((c, i) => {
    const before = row === null ? '' : table.rows[row][i];
    if (values[i] !== before) cells[c.name] = values[i];
  });
  if (row === null) return { kind: 'addRow', table: table.name, cells };
  return Object.keys(cells).length ? { kind: 'updateRow', table: table.name, id: table.ids[row], cells } : null;
}

/** The position of row `id` in `table` of `data`, or -1. */
export function rowOf(data: DatabaseData, table: string, id: string): number {
  return data.tables.find((t) => t.name === table)?.ids.indexOf(id) ?? -1;
}

/** Whether an error from core says the row is gone (spec "Rows": reload the grid). */
export function rowIsGone(error: string): boolean {
  return error.includes('no longer exists');
}

/**
 * Whether the grid reads its database again after the vault's objects
 * changed (a sync, the agent; design D7): not before it is loaded, and not
 * while a cell is being edited, which would lose what is typed.
 */
export function reloadOnObjects(changed: boolean, loaded: boolean, editing: boolean): boolean {
  return changed && loaded && !editing;
}

/** The tables a `ref` column of a table in `data` may point to. */
export function refTargets(data: DatabaseData): string[] {
  return data.tables.map((t) => t.name);
}
