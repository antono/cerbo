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
    expect(cellView(tags, 'gpu\nlinux', data, pages)).toMatchObject({ text: 'gpu, linux', invalid: false, missing: false });
    expect(cellView(tags, 'gpu\ngpu', data, pages).invalid).toBe(true);
    expect(refusal(tags, 'windows', data, pages)).toBe("Tags: expected one of the column's options");
  });
});

describe('cells of the newer types', () => {
  const file: DatabaseColumn = { name: 'photo', type: 'file' };
  const ATTACHMENT = 'b7000137-0000-4000-8000-000000000002';
  const gpu: DatabaseColumn = { name: 'GPU', type: 'page', class: 'hw:GPU' };
  const context = {
    files: [{ uuid: ATTACHMENT, title: 'case.jpg' }],
    inClass: (cls: string, uuid: string) => (cls === 'hw:GPU' ? uuid !== PAGE : null),
  };

  it('show a number with its unit, a duration in words and a date in local time', () => {
    expect(cellView({ name: 'VRAM', type: 'number', unit: 'GiB' }, '24', data, pages).text).toBe('24 GiB');
    expect(cellView({ name: 'time', type: 'duration' }, 'PT2H30M', data, pages).text).toBe('2 h 30 min');
    expect(cellView({ name: 'at', type: 'datetime' }, '2026-12-18T09:30', data, pages).text).toBe('2026-12-18 09:30');
  });

  it('link urls and emails', () => {
    expect(cellView({ name: 'site', type: 'url' }, 'https://example.org', data, pages).href).toBe('https://example.org');
    expect(cellView({ name: 'mail', type: 'email' }, 'a@b.org', data, pages).href).toBe('mailto:a@b.org');
  });

  it('show a file by its file name and a missing attachment as missing', () => {
    expect(cellView(file, `cerbo:///${ATTACHMENT}`, data, pages, context).text).toBe('case.jpg');
    const gone = cellView(file, `cerbo:///${PAGE}`, data, pages, context);
    expect(gone.missing).toBe(true);
    expect(cellNote(file, gone)).toBe('attachment not found');
  });

  it('show the values of a multiple cell as items', () => {
    const tags: DatabaseColumn = { name: 'Tags', type: 'enum', multiple: true, options: [{ value: 'gpu' }, { value: 'linux' }] };
    const view = cellView(tags, 'gpu\nlinux', data, pages);
    expect(view.items?.map((i) => i.text)).toEqual(['gpu', 'linux']);
    expect(view.text).toBe('gpu, linux');
  });

  it('mark a page that is not of the column class and still let it be saved', () => {
    const view = cellView(gpu, `cerbo:///${PAGE}`, data, pages, context);
    expect(view.notOfClass).toBe(true);
    expect(cellNote(gpu, view)).toBe('not a hw:GPU');
    expect(refusal(gpu, `cerbo:///${PAGE}`, data, pages, context)).toBeNull();
    expect(cellView(gpu, `cerbo:///${PAGE}`, data, pages, { inClass: () => null }).notOfClass).toBeUndefined();
  });
});
