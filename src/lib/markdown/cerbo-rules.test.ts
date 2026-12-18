import { describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ convertFileSrc: (path: string) => `asset://localhost/${path}` }));

const { createRenderer } = await import('./render');
const { titleToSlug } = await import('./cerbo-rules');

const render = (markdown: string, pages: string[] = ['Berlin']) =>
  createRenderer({
    page: true,
    cerbo: {
      getPages: () => pages,
      getVaultObjects: () => [],
      getVaultPath: () => '/vault/',
      getSlug: () => 'page',
    },
  }).render(markdown);

describe('wikilinks', () => {
  it('marks a link to a known page resolved and any other broken', () => {
    const html = render('[[Berlin]] and [[Paris Nord]]');
    expect(html).toContain('class="wikilink wikilink-resolved" data-wikilink="true" data-wikilink-title="Berlin" data-wikilink-slug="berlin" data-wikilink-resolved="true" href="#">Berlin</a>');
    expect(html).toContain('class="wikilink wikilink-broken"');
    expect(html).toContain('data-wikilink-slug="paris-nord"');
  });

  it('reads the page list once per render', () => {
    const getPages = vi.fn(() => ['A']);
    const r = createRenderer({ page: true, cerbo: { getPages, getVaultObjects: () => [], getVaultPath: () => null, getSlug: () => null } });
    r.render('[[A]] [[B]] [[C]]');
    expect(getPages).toHaveBeenCalledTimes(1);
  });

  it('escapes the title', () => {
    expect(render('[[a<b>"c]]')).toContain('data-wikilink-title="a&lt;b&gt;&quot;c"');
  });

  it('embeds an image file and links any other file', () => {
    expect(render('![[shot.png]]')).toContain('<img src="asset://localhost//vault/page/assets/shot.png" alt="shot.png" data-wikilink-asset="true">');
    const html = render('![[doc.pdf]]');
    expect(html).toContain('class="asset-link" data-asset="true" data-asset-filename="doc.pdf" href="#">📎 doc.pdf</a>');
  });

  it('leaves wikilink syntax in code alone', () => {
    expect(render('`[[Berlin]]`')).not.toContain('data-wikilink');
  });
});

describe('assets', () => {
  it('points an asset link at no URL and names the decoded file', () => {
    const html = render('[doc](assets/my%20doc.pdf) [other](./assets/x.pdf)');
    expect(html).toContain('href="#" data-asset="true" data-asset-filename="my doc.pdf"');
    expect(html).toContain('data-asset-filename="x.pdf"');
  });

  it('gives an asset image its file URL', () => {
    expect(render('![x](assets/a%20b.png)')).toContain('src="asset://localhost//vault/page/assets/a b.png"');
  });
});

describe('without a cerbo context', () => {
  it('renders the syntax as plain markdown', () => {
    const html = createRenderer({ page: false }).render('[[Berlin]] [Berlin]{schema:Place}');
    expect(html).not.toContain('data-wikilink');
    expect(html).not.toContain('mention');
  });
});

describe('titleToSlug', () => {
  it('strips diacritics and punctuation', () => {
    expect(titleToSlug('Zürich Nord 137!')).toBe('zurich-nord-137');
  });
});
