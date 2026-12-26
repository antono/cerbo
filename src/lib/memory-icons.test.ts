// @vitest-environment jsdom
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';
import GlobalSearch from './GlobalSearch.svelte';
import LinkListSection from './LinkListSection.svelte';
import { app } from './stores.svelte';
import type { BacklinkEntry } from './stores.svelte';

const MEMORY = 'b7000137-0000-4000-8000-000000000004';
const PAGE = 'b7000137-0000-4000-8000-000000000003';
const VIEW = 'b7000137-0000-4000-8000-000000000005';

let mounted: ReturnType<typeof mount> | undefined;
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = '';
});

function withObjects() {
  app.activeVaultId = '99999999-aaaa-bbbb-cccc-dddddddddddd';
  app.pages = [{ uuid: PAGE, title: 'Trip', virtualPath: null }];
  app.vaultObjects = [
    { uuid: PAGE, title: 'Trip', objectType: 'Note', file: null },
    { uuid: MEMORY, title: 'Trip rule', objectType: 'Memory', file: null },
    { uuid: VIEW, title: 'List', objectType: 'View', file: null },
  ];
  app.views = [{ uuid: VIEW, title: 'List' }];
  app.temporary = [];
}

describe('memory icons in lists', () => {
  it('marks a memory search hit with the Brain icon and its type label', () => {
    withObjects();
    app.searchPrefill = 'Trip';
    app.searchOpens = 0;
    mounted = mount(GlobalSearch, { target: document.body, props: { onClose: () => {} } });
    flushSync();
    const hit = document.querySelector<HTMLElement>(`.result-item[data-uuid="${MEMORY}"]`);
    expect(hit).not.toBeNull();
    expect(hit?.querySelector('.result-type')?.textContent?.trim()).toBe('Agent memory');
    expect(hit?.querySelector('svg')?.getAttribute('class')).toContain('lucide-brain');
  });

  it('marks a memory backlink with the Brain icon while a view keeps its view icon', () => {
    const entries: BacklinkEntry[] = [
      { uuid: MEMORY, title: 'Trip rule', objectType: 'Memory' },
      { uuid: VIEW, title: 'List', objectType: 'View' },
      { uuid: PAGE, title: 'Trip', objectType: 'Note' },
    ];
    mounted = mount(LinkListSection, {
      target: document.body,
      props: {
        id: 'backlinks',
        title: 'Backlinks',
        entries,
        status: 'ready',
        message: '',
        loadingText: 'Loading',
        emptyText: 'Empty',
      },
    });
    flushSync();
    const buttons = Array.from(document.querySelectorAll<HTMLElement>('.link-item'));
    expect(buttons[0]?.querySelector('svg')?.getAttribute('class')).toContain('lucide-brain');
    expect(buttons[1]?.querySelector('svg')?.getAttribute('class')).toContain('lucide-list-tree');
    expect(buttons[2]?.querySelector('svg')).toBeNull();
    expect(buttons[0]?.textContent?.trim()).toBe('Trip rule');
  });
});
