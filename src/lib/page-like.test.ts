import { describe, expect, it } from 'vitest';
import { pageLikeTitles, uuidOfPageLikeTitle } from './page-like';

const PAGES = [
  { uuid: '00000000-0000-4000-8000-000000000137', title: 'Berlin' },
  { uuid: '00000000-0000-4000-8000-000000000138', title: 'Hardware' },
];
const OBJECTS = [
  ...PAGES.map((p) => ({ ...p, objectType: 'Note' })),
  { uuid: '00000000-0000-4000-8000-000000000139', title: 'Trip rule', objectType: 'Memory' },
  { uuid: '00000000-0000-4000-8000-000000000140', title: 'map.png', objectType: 'Attachment' },
  { uuid: '00000000-0000-4000-8000-000000000141', title: 'Library', objectType: 'Database' },
];

describe('page-like objects (Notes and Memories)', () => {
  it('lists page and memory titles, not other object types', () => {
    expect(pageLikeTitles(PAGES, OBJECTS)).toEqual(['Berlin', 'Hardware', 'Trip rule']);
  });

  it('finds a memory by title', () => {
    expect(uuidOfPageLikeTitle('Trip rule', PAGES, OBJECTS)).toBe('00000000-0000-4000-8000-000000000139');
  });

  it('finds a page by title and prefers a Note over a Memory with the same title', () => {
    expect(uuidOfPageLikeTitle('Berlin', PAGES, OBJECTS)).toBe(PAGES[0].uuid);
    expect(
      uuidOfPageLikeTitle('Berlin', PAGES, [
        { uuid: 'memory-uuid', title: 'Berlin', objectType: 'Memory' },
        ...OBJECTS,
      ]),
    ).toBe(PAGES[0].uuid);
  });

  it('returns undefined for an unknown title or a non-page object', () => {
    expect(uuidOfPageLikeTitle('Nowhere', PAGES, OBJECTS)).toBeUndefined();
    expect(uuidOfPageLikeTitle('map.png', PAGES, OBJECTS)).toBeUndefined();
    expect(uuidOfPageLikeTitle('Library', PAGES, OBJECTS)).toBeUndefined();
  });
});
