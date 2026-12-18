import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import type { DatabaseColumn, DatabaseData } from './database';
import { cellNote, cellView, columnFits, pageOptions, refOptions, refusal, rowLabel } from './types';

interface Case {
  type: string;
  value: string;
  fits: boolean;
  multiple?: boolean;
  options?: string[];
}

const fixture = new URL('../../../../core/tests/fixtures/database-values.json', import.meta.url);
const cases: Case[] = JSON.parse(readFileSync(fixture, 'utf8'));

const data: DatabaseData = {
  uuid: 'db',
  title: 'Library',
  tables: [
    {
      name: 'books',
      columns: [
        { name: 'title', type: 'string' },
        { name: 'author', type: 'ref', ref: 'authors' },
        { name: 'notes', type: 'page' },
      ],
      ids: ['b1'],
      rows: [['Dune', 'a1', '']],
    },
    { name: 'authors', columns: [{ name: 'Name', type: 'string' }], ids: ['a1', 'a2'], rows: [['Ursula'], ['']] },
  ],
};
const author: DatabaseColumn = { name: 'author', type: 'ref', ref: 'authors' };
const notes: DatabaseColumn = { name: 'notes', type: 'page' };
const PAGE = 'b7000137-0000-4000-8000-000000000001';
const pages = [{ uuid: PAGE, title: 'Reading' }];

describe('database column types', () => {
  it('agree with core on every case of the shared fixture', () => {
    expect(cases.length).toBeGreaterThan(60);
    for (const c of cases) {
      const column = { type: c.type, multiple: c.multiple, options: (c.options ?? []).map((value) => ({ value })) };
      expect([c.type, c.value, columnFits(column, c.value)]).toEqual([c.type, c.value, c.fits]);
    }
  });

  it('show a ref cell by the row it points to, and a missing row as missing', () => {
    expect(cellView(author, 'a1', data, pages)).toEqual({ text: 'Ursula', invalid: false, missing: false });
    expect(cellView(author, 'a2', data, pages).text).toBe('(empty row)');
    const gone = cellView(author, 'a9', data, pages);
    expect(gone.missing).toBe(true);
    expect(cellNote(author, gone)).toBe('row not found');
    expect(rowLabel(data, 'nope', 'a1')).toBeNull();
  });

  it('show a page cell by its title and open it', () => {
    expect(cellView(notes, `cerbo:///${PAGE}`, data, pages)).toEqual({ text: 'Reading', invalid: false, missing: false, page: PAGE });
    expect(cellView(notes, 'cerbo:///b7000137-0000-4000-8000-000000000099', data, pages).missing).toBe(true);
  });

  it('mark a stored value that does not fit with what the type expects', () => {
    const pagesCol: DatabaseColumn = { name: 'pages', type: 'number' };
    const view = cellView(pagesCol, 'many', data, pages);
    expect(view.invalid).toBe(true);
    expect(cellNote(pagesCol, view)).toBe('does not fit: expected a number, such as 137 or -1.5e3');
    expect(refusal(pagesCol, 'many', data, pages)).toBe('pages: expected a number, such as 137 or -1.5e3');
    expect(refusal(pagesCol, '', data, pages)).toBeNull();
    expect(refusal(author, 'a9', data, pages)).toContain('a row of the referenced table');
  });

  it('offer the rows of the referenced table and the pages', () => {
    expect(refOptions(data, 'authors')).toEqual([
      { value: 'a1', label: 'Ursula' },
      { value: 'a2', label: '(empty row)' },
    ]);
    expect(refOptions(data, undefined)).toEqual([]);
    expect(pageOptions(pages)).toEqual([{ value: `cerbo:///${PAGE}`, label: 'Reading' }]);
  });

  it('show a multiple cell by its values and mark a repeat as invalid', () => {
    const tags: DatabaseColumn = { name: 'Tags', type: 'enum', multiple: true, options: [{ value: 'gpu' }, { value: 'linux' }] };
    expect(cellView(tags, 'gpu\nlinux', data, pages)).toEqual({ text: 'gpu, linux', invalid: false, missing: false });
    expect(cellView(tags, 'gpu\ngpu', data, pages).invalid).toBe(true);
    expect(refusal(tags, 'windows', data, pages)).toBe("Tags: expected one of the column's options");
  });
});
