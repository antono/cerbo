import { describe, expect, it, vi } from 'vitest';
import { unified, type Processor } from 'unified';
import remarkParse from 'remark-parse';
import remarkRehype from 'remark-rehype';
import rehypeStringify from 'rehype-stringify';

vi.mock('@tauri-apps/api/core', () => ({
  convertFileSrc: (path: string) => `asset://localhost/${encodeURIComponent(path)}`,
}));
const openUrl = vi.fn(() => Promise.resolve());
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl }));
vi.mock('./WikilinkAutocomplete.svelte', () => ({ default: {} }));

const { wikilinkPlugin, attachPreviewClickHandler } = await import('./wikilink-plugin');

const UUID = 'f7e435db-9740-4a2a-8e57-b439c4f8bb18';
const VAULT = 'b2c3d4e5-0137-4a2a-8e57-b439c4f8c4f8';
const OTHER = '5a1c0e3f-0137-4627-8b5e-ac75a30c1990';

/** Render `markdown` through the plugin's remark and rehype transformers, as Carta does. */
async function render(markdown: string, objects: { uuid: string; title: string; objectType: string }[]) {
  const plugin = wikilinkPlugin({
    getPages: () => [],
    getVaultObjects: () => objects,
    onNavigate: () => {},
    onCreate: () => {},
    getVaultPath: () => '/vault',
    getSlug: () => 'page',
    getVaultId: () => VAULT,
  });
  const run = (type: 'remark' | 'rehype', processor: Processor<any, any, any, any, any>) => {
    for (const t of plugin.transformers ?? []) {
      if (t.type === type) (t.transform as (args: { processor: unknown }) => void)({ processor });
    }
  };
  const processor = unified().use(remarkParse) as unknown as Processor<any, any, any, any, any>;
  run('remark', processor);
  processor.use(remarkRehype);
  run('rehype', processor);
  processor.use(rehypeStringify);
  return String(await processor.process(markdown));
}

describe('wikilinkPlugin cerbo: images', () => {
  it('shows an Attachment object image from the vault', async () => {
    const html = await render(`![photo.png](cerbo:///${UUID})`, [
      { uuid: UUID, title: 'photo.png', objectType: 'Attachment' },
    ]);
    const path = encodeURIComponent(`/vault/.cerbo/objects/${UUID}/photo.png`);
    expect(html).toContain(`src="asset://localhost/${path}"`);
    expect(html).toContain(`data-cerbo-uuid="${UUID}"`);
  });

  it('falls back to the alt text before the object list has the new object', async () => {
    const html = await render(`![shot.png](cerbo:///${UUID})`, []);
    expect(html).toContain(encodeURIComponent(`/vault/.cerbo/objects/${UUID}/shot.png`));
  });

  it('shows an image named by the absolute IRI of the current vault', async () => {
    const html = await render(`![photo.png](cerbo://${VAULT}/${UUID})`, [
      { uuid: UUID, title: 'photo.png', objectType: 'Attachment' },
    ]);
    expect(html).toContain(encodeURIComponent(`/vault/.cerbo/objects/${UUID}/photo.png`));
  });

  it('does not resolve images of other vaults or old forms', async () => {
    for (const src of [`cerbo://${OTHER}/${UUID}`, `cerbo://objects/${UUID}`, `cerbo://${UUID}`]) {
      const html = await render(`![photo.png](${src})`, [{ uuid: UUID, title: 'photo.png', objectType: 'Attachment' }]);
      expect(html).not.toContain('asset://');
      expect(html).not.toContain('data-cerbo-uuid');
    }
  });

  it('leaves other images alone', async () => {
    const html = await render('![x](https://example.org/137.png)', []);
    expect(html).toContain('src="https://example.org/137.png"');
  });
});

describe('wikilinkPlugin cerbo: links', () => {
  it('marks a vault-relative link as an object link and keeps its href', async () => {
    const html = await render(`[Berlin](cerbo:///${UUID})`, []);
    expect(html).toContain(`href="cerbo:///${UUID}"`);
    expect(html).toContain('data-cerbo-link="true"');
    expect(html).toContain(`data-cerbo-uuid="${UUID}"`);
  });

  it('marks a link to the current vault as an object link', async () => {
    const html = await render(`[Berlin](cerbo://${VAULT}/${UUID.toUpperCase()})`, []);
    expect(html).toContain('data-cerbo-link="true"');
    expect(html).toContain(`data-cerbo-uuid="${UUID}"`);
  });

  it('marks a link to another vault as foreign', async () => {
    const html = await render(`[Elsewhere](cerbo://${OTHER}/${UUID})`, []);
    expect(html).toContain(`href="cerbo://${OTHER}/${UUID}"`);
    expect(html).toContain('data-cerbo-foreign="true"');
    expect(html).not.toContain('data-cerbo-link');
  });

  it('does not mark old forms, terms or system URIs', async () => {
    for (const href of [
      `cerbo://objects/${UUID}`,
      `cerbo://${UUID}`,
      `cerbo:///${UUID}#Recipe`,
      'cerbo://system/ontology/slug',
    ]) {
      const html = await render(`[x](${href})`, []);
      expect(html).not.toContain('data-cerbo-link');
      expect(html).not.toContain('data-cerbo-foreign');
    }
  });
});

/** A fake `<a>` with the given attributes, enough for the click handler. */
function fakeLink(attrs: Record<string, string>) {
  const doc = { getElementById: vi.fn(() => ({ scrollIntoView: vi.fn() })) };
  const link = {
    ownerDocument: doc,
    getAttribute: (name: string) => attrs[name] ?? null,
    hasAttribute: (name: string) => name in attrs,
    closest: () => link,
  };
  return link;
}

function clickOn(attrs: Record<string, string>, handlers: Partial<Parameters<typeof attachPreviewClickHandler>[1]> = {}) {
  let listener: ((ev: MouseEvent) => void) | undefined;
  const preview = {
    addEventListener: (_: string, fn: (ev: MouseEvent) => void) => (listener = fn),
    removeEventListener: () => {},
  } as unknown as HTMLElement;
  const options = {
    onNavigate: vi.fn(),
    onCreate: vi.fn(),
    onOpenAsset: vi.fn(),
    onResolveCerboLink: vi.fn(() => Promise.resolve()),
    onForeignCerboLink: vi.fn(),
    ...handlers,
  };
  attachPreviewClickHandler(preview, options);
  const link = fakeLink(attrs);
  const ev = { target: link, preventDefault: vi.fn() } as unknown as MouseEvent;
  listener!(ev);
  return { ev, options, link };
}

describe('attachPreviewClickHandler', () => {
  it('opens the object of a current-vault link without navigating', () => {
    const { ev, options } = clickOn({ href: `cerbo:///${UUID}`, 'data-cerbo-link': 'true', 'data-cerbo-uuid': UUID });
    expect(ev.preventDefault).toHaveBeenCalled();
    expect(options.onResolveCerboLink).toHaveBeenCalledWith(UUID);
  });

  it('shows a notice for a link to another vault and stays', () => {
    const href = `cerbo://${OTHER}/${UUID}`;
    const { ev, options } = clickOn({ href, 'data-cerbo-foreign': 'true' });
    expect(ev.preventDefault).toHaveBeenCalled();
    expect(options.onForeignCerboLink).toHaveBeenCalledWith(href);
    expect(options.onResolveCerboLink).not.toHaveBeenCalled();
  });

  it('never lets an old, relative or unknown link navigate the webview', () => {
    for (const href of [`cerbo://${UUID}`, `cerbo://objects/${UUID}`, 'other/page.md', 'mailto:x@example.org', '']) {
      const { ev, options } = clickOn(href ? { href } : {});
      expect(ev.preventDefault).toHaveBeenCalled();
      expect(options.onResolveCerboLink).not.toHaveBeenCalled();
      expect(options.onForeignCerboLink).not.toHaveBeenCalled();
    }
  });

  it('opens http(s) links outside the app', () => {
    const { ev } = clickOn({ href: 'https://example.org/137' });
    expect(ev.preventDefault).toHaveBeenCalled();
    expect(openUrl).toHaveBeenCalledWith('https://example.org/137');
  });

  it('scrolls to an in-page anchor instead of changing the URL', () => {
    const { ev, link } = clickOn({ href: '#heading-137' });
    expect(ev.preventDefault).toHaveBeenCalled();
    expect(link.ownerDocument.getElementById).toHaveBeenCalledWith('heading-137');
  });
});
