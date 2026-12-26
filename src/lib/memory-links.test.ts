// @vitest-environment jsdom
import { ensureSyntaxTree } from '@codemirror/language';
import { describe, expect, it, vi } from 'vitest';
import { type CerboLinkContext, computeCerboLinks } from './cerbo-links';
import { createRenderer } from './markdown/render';
import { makeState } from './markdown-editor-state';
import { app, canOpenObject, pageLikeUuid, pageTitles } from './stores.svelte';
import { attachPreviewClickHandler } from './wikilink-plugin';

const VAULT = '99999999-aaaa-bbbb-cccc-dddddddddddd';
const MEMORY = 'b7000137-0000-4000-8000-000000000004';
const GONE = '11111111-2222-3333-4444-555555555555';

function withMemory() {
  app.activeVaultId = VAULT;
  app.pages = [];
  app.vaultObjects = [
    { uuid: MEMORY, title: 'Trip rule', objectType: 'Memory', file: null },
  ];
  app.views = [];
  app.temporary = [];
}

function cerboContext(): CerboLinkContext {
  return {
    vaultId: () => app.activeVaultId,
    hasObject: (uuid) => canOpenObject(uuid),
    pageUuid: (title) => pageLikeUuid(title),
    open: () => {},
  };
}

describe('internal links to agent memories', () => {
  it('resolves a cerbo link and a wikilink to a memory in the write mode', () => {
    withMemory();
    const ctx = cerboContext();
    const doc = `see [Trip rule](cerbo:///${MEMORY}) or [[Trip rule]] and [Gone](cerbo:///${GONE})`;
    const state = makeState(doc, { theme: 'light' });
    ensureSyntaxTree(state, doc.length, 5000);
    const set = computeCerboLinks(state, [{ from: 0, to: doc.length }], ctx);
    const styled: string[] = [];
    for (const c = set.iter(); c.value; c.next()) {
      styled.push(`${doc.slice(c.from, c.to)}:${c.value.spec.attributes['data-cerbo-resolved'] === 'true' ? 'resolved' : 'broken'}`);
    }
    expect(styled).toEqual(['Trip rule:resolved', 'Trip rule:resolved', 'Gone:broken']);
  });

  it('renders a memory link and wikilink as clickable and resolved in the preview', () => {
    withMemory();
    const md = createRenderer({
      page: true,
      cerbo: {
        getPages: () => pageTitles(),
        getVaultObjects: () => app.vaultObjects,
        getVaultPath: () => null,
        getSlug: () => null,
        getVaultId: () => app.activeVaultId,
      },
    });
    const html = md.render(`[Trip rule](cerbo:///${MEMORY}) and [[Trip rule]]`);
    expect(html).toContain(`data-cerbo-link="true" data-cerbo-uuid="${MEMORY}"`);
    expect(html).toContain('data-wikilink-title="Trip rule" data-wikilink-slug="trip-rule" data-wikilink-resolved="true"');
  });

  it('navigates to a memory on preview link clicks and leaves broken links to creation', () => {
    withMemory();
    const div = document.createElement('div');
    const onNavigate = vi.fn();
    const onCreate = vi.fn();
    const onResolveCerboLink = vi.fn(() => Promise.resolve());
    const detach = attachPreviewClickHandler(div, {
      onNavigate: (title) => {
        const uuid = pageLikeUuid(title);
        if (uuid) onNavigate(uuid);
      },
      onCreate,
      onResolveCerboLink,
    });
    div.innerHTML = createRenderer({
      page: true,
      cerbo: {
        getPages: () => pageTitles(),
        getVaultObjects: () => app.vaultObjects,
        getVaultPath: () => null,
        getSlug: () => null,
        getVaultId: () => app.activeVaultId,
      },
    }).render(`[Trip rule](cerbo:///${MEMORY}) [[Trip rule]] [[Nowhere]]`);

    const links = Array.from(div.querySelectorAll('a'));
    links[0].click();
    links[1].click();
    links[2].click();
    expect(onResolveCerboLink).toHaveBeenCalledWith(MEMORY);
    expect(onNavigate).toHaveBeenCalledWith(MEMORY);
    expect(onCreate).toHaveBeenCalledWith('Nowhere');
    detach();
  });
});
