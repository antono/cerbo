import { describe, expect, it } from 'vitest';
import type { DatabaseData, DatabaseTable } from './database';
import { cellEdit, formEdit, gridKey, needsIds, nextCell, reloadOnObjects, rowIsGone, rowOf, toggled } from './grid';

const books: DatabaseTable = {
  name: 'books',
  columns: [
    { name: 'title', type: 'string' },
    { name: 'pages', type: 'number' },
    { name: 'read', type: 'bool' },
  ],
  ids: ['b1', 'b2'],
  rows: [
    ['Dune', '412', 'true'],
    ['Eden', '', ''],
  ],
};
const at = (row: number, col: number) => ({ row, col });

describe('database grid keys', () => {
  it('moves with arrows, Home and End, and stays inside the grid', () => {
    expect(gridKey({ key: 'ArrowDown' }, at(0, 0), 2, 3, 'string')).toEqual({ kind: 'move', to: at(1, 0) });
    expect(gridKey({ key: 'ArrowDown' }, at(1, 0), 2, 3, 'string')).toEqual({ kind: 'move', to: at(1, 0) });
    expect(gridKey({ key: 'ArrowLeft' }, at(0, 0), 2, 3, 'string')).toEqual({ kind: 'move', to: at(0, 0) });
    expect(gridKey({ key: 'End' }, at(0, 0), 2, 3, 'string')).toEqual({ kind: 'move', to: at(0, 2) });
  });

  it('moves with Tab across rows and back with Shift+Tab', () => {
    expect(gridKey({ key: 'Tab' }, at(0, 2), 2, 3, 'bool')).toEqual({ kind: 'move', to: at(1, 0) });
    expect(gridKey({ key: 'Tab', shift: true }, at(1, 0), 2, 3, 'string')).toEqual({ kind: 'move', to: at(0, 2) });
    expect(gridKey({ key: 'Tab' }, at(1, 2), 2, 3, 'bool')).toEqual({ kind: 'none' });
    expect(nextCell(at(0, 0), 0, 3)).toBeNull();
  });

  it('starts editing on Enter, F2 or a typed character, and toggles a bool', () => {
    expect(gridKey({ key: 'Enter' }, at(0, 0), 2, 3, 'string')).toEqual({ kind: 'edit' });
    expect(gridKey({ key: 'F2' }, at(0, 1), 2, 3, 'number')).toEqual({ kind: 'edit' });
    expect(gridKey({ key: '7' }, at(0, 1), 2, 3, 'number')).toEqual({ kind: 'edit', initial: '7' });
    expect(gridKey({ key: 'a' }, at(0, 0), 2, 3, 'ref')).toEqual({ kind: 'edit' });
    for (const type of ['enum', 'file', 'datetime']) expect(gridKey({ key: 'a' }, at(0, 0), 2, 3, type)).toEqual({ kind: 'edit' });
    expect(gridKey({ key: 'n', ctrl: true }, at(0, 0), 2, 3, 'string')).toEqual({ kind: 'none' });
    expect(gridKey({ key: ' ' }, at(0, 2), 2, 3, 'bool')).toEqual({ kind: 'toggle' });
    expect(gridKey({ key: 'Enter' }, at(0, 2), 2, 3, 'bool')).toEqual({ kind: 'toggle' });
    expect(gridKey({ key: 'x' }, at(0, 2), 2, 3, 'bool')).toEqual({ kind: 'none' });
    expect([toggled('true'), toggled('false'), toggled('')]).toEqual(['false', 'true', 'true']);
  });
});

describe('database grid edits', () => {
  it('saves one cell by row id and column name', () => {
    expect(cellEdit(books, 1, 1, '137')).toEqual({ kind: 'updateRow', table: 'books', id: 'b2', cells: { pages: '137' } });
  });

  it('saves only what a row form changed, and a new row whole', () => {
    expect(formEdit(books, 0, ['Dune', '413', 'true'])).toEqual({ kind: 'updateRow', table: 'books', id: 'b1', cells: { pages: '413' } });
    expect(formEdit(books, 0, ['Dune', '412', 'true'])).toBeNull();
    expect(formEdit(books, null, ['Solaris', '', ''])).toEqual({ kind: 'addRow', table: 'books', cells: { title: 'Solaris' } });
  });

  it('reloads on a change of the vault objects unless loading or editing', () => {
    expect(reloadOnObjects(true, true, false)).toBe(true);
    expect(reloadOnObjects(false, true, false)).toBe(false);
    expect(reloadOnObjects(true, false, false)).toBe(false);
    expect(reloadOnObjects(true, true, true)).toBe(false);
  });

  it('knows a table without ids, a row by id and a gone row', () => {
    expect(needsIds(books)).toBe(false);
    expect(needsIds({ ...books, ids: ['', ''] })).toBe(true);
    const data: DatabaseData = { uuid: 'db', title: 'L', tables: [books] };
    expect(rowOf(data, 'books', 'b2')).toBe(1);
    expect(rowOf(data, 'nope', 'b2')).toBe(-1);
    expect(rowIsGone('the row no longer exists in table "books"')).toBe(true);
  });
});
