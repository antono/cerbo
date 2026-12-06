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

const { wikilinkPlugin, attachPreviewClickHandler, resolvePendingImages, resolveDownloadedAttachments } = await import('./wikilink-plugin');

const UUID = 'f7e435db-9740-4a2a-8e57-b439c4f8bb18';
const VAULT = 'b2c3d4e5-0137-4a2a-8e57-b439c4f8c4f8';
const OTHER = '5a1c0e3f-0137-4627-8b5e-ac75a30c1990';

/** Render `markdown` through the plugin's remark and rehype transformers, as Carta does. */
async function render(
  markdown: string,
  objects: { uuid: string; title: string; objectType: string; file?: string | null; notDownloaded?: boolean }[],
  onUnknownObject?: (uuid: string) => void,
) {
  const plugin = wikilinkPlugin({
    onUnknownObject,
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
  it('shows an Attachment object image from the file path the backend gives', async () => {
    const file = `/vault/vault/${UUID}/photo.png`;
    const html = await render(`![photo.png](cerbo:///${UUID})`, [
      { uuid: UUID, title: 'photo.png', objectType: 'Attachment', file },
    ]);
    expect(html).toContain(`src="asset://localhost/${encodeURIComponent(file)}"`);
    expect(html).toContain(`data-cerbo-uuid="${UUID}"`);
  });

  it('never builds a vault path itself', async () => {
    // Before the object list has the new object, or for an object without a
    // file, the image keeps its cerbo: src.
    for (const objects of [[], [{ uuid: UUID, title: 'shot.png', objectType: 'Attachment', file: null }]]) {
      const html = await render(`![shot.png](cerbo:///${UUID})`, objects);
      expect(html).not.toContain('asset://');
      expect(html).toContain(`src="cerbo:///${UUID}"`);
    }
  });

  it('asks for a reload when the object list does not know the image yet', async () => {
    const onUnknownObject = vi.fn();
    const html = await render(`![shot.png](cerbo:///${UUID})`, [], onUnknownObject);
    expect(onUnknownObject).toHaveBeenCalledWith(UUID);
    expect(html).toContain(`data-cerbo-pending="${UUID}"`);

    onUnknownObject.mockClear();
    const file = `/vault/vault/${UUID}/shot.png`;
    await render(`![shot.png](cerbo:///${UUID})`, [{ uuid: UUID, title: 'shot.png', objectType: 'Attachment', file }], onUnknownObject);
    expect(onUnknownObject).not.toHaveBeenCalled();
  });

  it('resolves pending images in place once the list has their file', () => {
    const attrs = (init: Record<string, string>) => {
      const a = new Map(Object.entries(init));
      return {
        a,
        getAttribute: (n: string) => a.get(n) ?? null,
        setAttribute: (n: string, v: string) => void a.set(n, v),
        removeAttribute: (n: string) => void a.delete(n),
      };
    };
    const known = attrs({ src: `cerbo:///${UUID}`, 'data-cerbo-pending': UUID });
    const unknown = attrs({ src: `cerbo:///${OTHER}`, 'data-cerbo-pending': OTHER });
    const file = `/vault/vault/${UUID}/shot.png`;
    const n = resolvePendingImages({ querySelectorAll: () => [known, unknown] }, [
      { uuid: UUID, title: 'shot.png', objectType: 'Attachment', file },
    ]);
    expect(n).toBe(1);
    expect(known.a.get('src')).toBe(`asset://localhost/${encodeURIComponent(file)}`);
    expect(known.a.get('data-cerbo-uuid')).toBe(UUID);
    expect(known.a.has('data-cerbo-pending')).toBe(false);
    expect(unknown.a.get('src')).toBe(`cerbo:///${OTHER}`);
    expect(unknown.a.get('data-cerbo-pending')).toBe(OTHER);
  });

  it('shows an image named by the absolute IRI of the current vault', async () => {
    const file = `/vault/vault/${UUID}/photo.png`;
    const html = await render(`![photo.png](cerbo://${VAULT}/${UUID})`, [
      { uuid: UUID, title: 'photo.png', objectType: 'Attachment', file },
    ]);
    expect(html).toContain(encodeURIComponent(file));
  });

  it('does not resolve images of other vaults or old forms', async () => {
    for (const src of [`cerbo://${OTHER}/${UUID}`, `cerbo://objects/${UUID}`, `cerbo://${UUID}`]) {
      const html = await render(`![photo.png](${src})`, [
        { uuid: UUID, title: 'photo.png', objectType: 'Attachment', file: `/vault/vault/${UUID}/photo.png` },
      ]);
      expect(html).not.toContain('asset://');
      expect(html).not.toContain('data-cerbo-uuid');
    }
  });

  it('leaves other images alone', async () => {
    const html = await render('![x](https://example.org/137.png)', []);
    expect(html).toContain('src="https://example.org/137.png"');
  });
});

describe('wikilinkPlugin: attachments not downloaded', () => {
  // Spec `vault-git-lfs` "Missing attachment content": the file holds only
  // the LFS pointer, so the page shows "not downloaded", never the pointer.
  const missing = { uuid: UUID, title: 'scan.png', objectType: 'Attachment', file: null, notDownloaded: true };

  it('shows a placeholder instead of the image, and asks for no reload', async () => {
    const onUnknownObject = vi.fn();
    const html = await render(`![scan](cerbo:///${UUID})`, [missing], onUnknownObject);
    expect(html).not.toContain('<img');
    expect(html).not.toContain('asset://');
    expect(html).toContain(`data-cerbo-not-downloaded="${UUID}"`);
    expect(html).toContain('data-cerbo-image="true"');
    expect(html).toContain('scan: not downloaded');
    expect(onUnknownObject).not.toHaveBeenCalled();
  });

  it('marks a link to it as not downloaded', async () => {
    const html = await render(`[scan](cerbo:///${UUID})`, [missing]);
    expect(html).toContain(`data-cerbo-uuid="${UUID}"`);
    expect(html).toContain(`data-cerbo-not-downloaded="${UUID}"`);
    expect(html).toContain('class="cerbo-link cerbo-not-downloaded"');
  });

  it('turns a pending image into the placeholder once the list says it is not downloaded', () => {
    const a = new Map([['data-cerbo-pending', UUID], ['alt', 'scan']]);
    let replaced: unknown = null;
    const img = {
      getAttribute: (n: string) => a.get(n) ?? null,
      setAttribute: (n: string, v: string) => void a.set(n, v),
      removeAttribute: (n: string) => void a.delete(n),
      replaceWith: (node: unknown) => {
        replaced = node;
      },
    };
    const n = resolvePendingImages({ querySelectorAll: () => [img] }, [missing], (label, alt, uuid) => ({ label, alt, uuid }));
    expect(n).toBe(1);
    expect(replaced).toEqual({ label: 'scan: not downloaded', alt: 'scan', uuid: UUID });
    expect(a.has('src')).toBe(false);
  });

  it('shows the image in place once a sync downloaded it', () => {
    const attrs = (tagName: string, init: Record<string, string>) => {
      const a = new Map(Object.entries(init));
      const classes = new Set(['cerbo-not-downloaded']);
      const el = {
        a,
        classes,
        tagName,
        replacedWith: null as unknown,
        getAttribute: (n: string) => a.get(n) ?? null,
        removeAttribute: (n: string) => void a.delete(n),
        classList: { remove: (...t: string[]) => t.forEach((x) => classes.delete(x)) },
        replaceWith: (node: unknown) => {
          el.replacedWith = node;
        },
      };
      return el;
    };
    const image = attrs('SPAN', { 'data-cerbo-not-downloaded': UUID, 'data-cerbo-image': 'true', 'data-alt': 'scan' });
    const link = attrs('A', { 'data-cerbo-not-downloaded': UUID, title: 'Not downloaded' });
    const still = attrs('SPAN', { 'data-cerbo-not-downloaded': OTHER, 'data-cerbo-image': 'true' });
    const file = `/vault/vault/${UUID}/scan.png`;
    const n = resolveDownloadedAttachments(
      { querySelectorAll: () => [image, link, still] },
      [
        { uuid: UUID, title: 'scan.png', objectType: 'Attachment', file },
        { uuid: OTHER, title: 'other.png', objectType: 'Attachment', file: null, notDownloaded: true },
      ],
      (src, alt, uuid) => ({ src, alt, uuid }),
    );
    expect(n).toBe(2);
    expect(image.replacedWith).toEqual({ src: `asset://localhost/${encodeURIComponent(file)}`, alt: 'scan', uuid: UUID });
    expect(link.a.has('data-cerbo-not-downloaded')).toBe(false);
    expect(link.classes.has('cerbo-not-downloaded')).toBe(false);
    expect(still.replacedWith).toBeNull();
    expect(still.a.get('data-cerbo-not-downloaded')).toBe(OTHER);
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
