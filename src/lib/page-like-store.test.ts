import { describe, expect, it } from 'vitest';
import { app, canOpenObject, pageLikeUuid, pageTitles } from './stores.svelte';

const MEMORY = '00000000-0000-4000-8000-000000000139';
const PAGE = '00000000-0000-4000-8000-000000000137';

describe('memory links in the store', () => {
  it('treats a memory as openable and finds it by title', () => {
    app.pages = [{ uuid: PAGE, title: 'Berlin', virtualPath: null }];
    app.vaultObjects = [
      { uuid: PAGE, title: 'Berlin', objectType: 'Note', file: null },
      { uuid: MEMORY, title: 'Trip rule', objectType: 'Memory', file: null },
    ];
    app.views = [];
    app.temporary = [];

    expect(canOpenObject(MEMORY)).toBe(true);
    expect(pageLikeUuid('Trip rule')).toBe(MEMORY);
    expect(pageTitles()).toEqual(['Berlin', 'Trip rule']);
    expect(canOpenObject('00000000-0000-4000-8000-000000000999')).toBe(false);
  });
});
