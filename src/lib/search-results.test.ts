import { describe, expect, it } from 'vitest';
import { searchHits } from './search-results';

const sources = {
  pages: [
    { uuid: 'p2', title: 'Reading list' },
    { uuid: 'p1', title: 'Index' },
  ],
  objects: [
    { uuid: 'p1', title: 'Index', objectType: 'Note' },
    { uuid: 'db', title: 'Library', objectType: 'Database' },
    { uuid: 'img', title: 'cover.png', objectType: 'Attachment' },
    { uuid: 'v1', title: 'Reading view', objectType: 'View' },
    { uuid: 'odd', title: 'Reading odd', objectType: 'Unknown' },
  ],
  views: [
    { uuid: 'all', title: 'All notes', default: true },
    { uuid: 'v1', title: 'Reading view' },
    { uuid: 'v2', title: 'Projects' },
  ],
};

describe('searchHits', () => {
  it('finds every object type by title, pages first, the rest by title', () => {
    expect(searchHits('', sources).map((h) => h.uuid)).toEqual(['p2', 'p1', 'img', 'db', 'v2', 'odd', 'v1']);
  });

  it('matches case-insensitively, any object type', () => {
    expect(searchHits('LIBR', sources)).toEqual([{ uuid: 'db', title: 'Library', objectType: 'Database' }]);
    expect(searchHits('cover', sources).map((h) => h.objectType)).toEqual(['Attachment']);
    expect(searchHits('projects', sources)).toEqual([{ uuid: 'v2', title: 'Projects', objectType: 'View' }]);
  });

  it('lists a page once, as a page, and leaves out the default view', () => {
    const hits = searchHits('', sources);
    expect(hits.filter((h) => h.uuid === 'p1')).toEqual([{ uuid: 'p1', title: 'Index', objectType: 'Note' }]);
    expect(hits.some((h) => h.uuid === 'all')).toBe(false);
  });

  it('leaves out objects that cannot be opened', () => {
    const hits = searchHits('reading', { ...sources, openable: (uuid) => uuid !== 'odd' });
    expect(hits.map((h) => h.uuid)).toEqual(['p2', 'v1']);
  });

  it('lists at most the limit', () => {
    expect(searchHits('', sources, 3)).toHaveLength(3);
  });
});

describe('searchHits ranking', () => {
  const titled = (...titles: string[]) => ({
    pages: titles.map((title, i) => ({ uuid: `p${i}`, title })),
    objects: [],
    views: [],
  });
  const titles = (hits: { title: string }[]) => hits.map((h) => h.title);

  it('puts the whole title, then its start, then a word start, then the rest', () => {
    const src = titled('My notes', 'Denoted', 'Notebook', 'Note');
    expect(titles(searchHits('note', src))).toEqual(['Note', 'Notebook', 'My notes', 'Denoted']);
  });

  it('counts a word start after punctuation', () => {
    expect(titles(searchHits('trip', titled('Atrip', 'Berlin-trip')))).toEqual(['Berlin-trip', 'Atrip']);
  });

  it('reads ё as е and ignores case', () => {
    expect(titles(searchHits('елк', titled('Ёлка', 'Сосна')))).toEqual(['Ёлка']);
    expect(titles(searchHits('ЁЛК', titled('елка')))).toEqual(['елка']);
  });

  it('breaks a tie by the search history', () => {
    const src = { ...titled('Berlin trip', 'Berlin flat'), history: new Map([['p1', 100]]) };
    expect(titles(searchHits('berl', src))).toEqual(['Berlin flat', 'Berlin trip']);
  });

  it('never lets the history beat a better match', () => {
    const src = { ...titled('Old berlin', 'Berlin'), history: new Map([['p0', 1000]]) };
    expect(titles(searchHits('berlin', src))).toEqual(['Berlin', 'Old berlin']);
  });

  it('lists the history first when nothing is typed, in its order', () => {
    const history = new Map([
      ['db', 300],
      ['p1', 100],
    ]);
    expect(searchHits('', { ...sources, history }).map((h) => h.uuid)).toEqual([
      'db', 'p1', 'p2', 'img', 'v2', 'odd', 'v1',
    ]);
  });

  it('skips history entries that are gone or cannot be opened', () => {
    const history = new Map([
      ['gone', 500],
      ['odd', 400],
      ['p1', 100],
    ]);
    const hits = searchHits('', { ...sources, history, openable: (uuid) => uuid !== 'odd' });
    expect(hits.map((h) => h.uuid)).toEqual(['p1', 'p2', 'img', 'db', 'v2', 'v1']);
  });
});
