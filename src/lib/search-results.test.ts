import { describe, expect, it } from 'vitest';
import { searchHits } from './search-results';

const sources = {
  pages: [
    { uuid: 'p2', title: 'Reading list' },
    { uuid: 'p1', title: 'Index' },
  ],
  objects: [
    { uuid: 'p1', title: 'Index', objectType: 'Product' },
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
    expect(hits.filter((h) => h.uuid === 'p1')).toEqual([{ uuid: 'p1', title: 'Index', objectType: 'Product' }]);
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
