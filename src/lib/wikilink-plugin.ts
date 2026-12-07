/**
 * Carta plugin for [[wikilink]] syntax and local assets.
 */

import type { Plugin } from 'carta-md';
import { findAndReplace, type ReplaceFunction } from 'mdast-util-find-and-replace';
import { visit } from 'unist-util-visit';
import type { Root as MdastRoot, Image } from 'mdast';
import type { Root as HastRoot, Element } from 'hast';
import { convertFileSrc } from '@tauri-apps/api/core';
import { openUrl } from '@tauri-apps/plugin-opener';
import WikilinkAutocomplete from './WikilinkAutocomplete.svelte';
import { isForeignObjectUri, objectUuidInVault } from './cerbo-uri';

// ── Custom mdast node ─────────────────────────────────────────────────────────

interface WikilinkNode {
  type: 'wikilink';
  value: string; // original title text
  data: {
    hName: string;
    hProperties: Record<string, string>;
    hChildren: Array<{ type: 'text'; value: string }>;
  };
}

declare module 'mdast' {
  interface StaticPhrasingContentMap {
    wikilink: WikilinkNode;
  }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/** Derive a slug from a page title (mirrors Rust derive_slug logic). */
function titleToSlug(title: string): string {
  return title
    .toLowerCase()
    .normalize('NFKD')
    .replace(/[\u0300-\u036f]/g, '') // strip diacritics
    .replace(/[^a-z0-9\s-]/g, '')
    .trim()
    .replace(/[\s_]+/g, '-')
    .replace(/-+/g, '-')
    .replace(/^-+|-+$/g, '');
}

// ── Plugin factory ────────────────────────────────────────────────────────────

export interface VaultObject {
  uuid: string;
  title: string;
  objectType: string;
  /** Absolute path of an Attachment's file, from the backend (never built here). */
  file?: string | null;
  /** An Attachment whose bytes were never downloaded (LFS): no file, shown as not downloaded. */
  notDownloaded?: boolean;
}

export interface WikilinkPluginOptions {
  /** Reactive getter — called each render cycle to get the current page list. */
  getPages: () => string[];
  /** Reactive getter — called each render cycle to get vault objects with UUIDs. */
  getVaultObjects: () => VaultObject[];
  /** Reactive getter — pages with their virtual path, searched by the link picker. */
  getPagePaths?: () => { uuid: string; virtualPath: string | null }[];
  /** Called when the user clicks a resolved wikilink. */
  onNavigate: (slug: string) => void;
  /** Called when the user clicks a broken wikilink (offer to create). */
  onCreate: (title: string) => void;
  /** The current vault root path getter. */
  getVaultPath: () => string | null | undefined;
  /** The current page slug getter. */
  getSlug: () => string | null | undefined;
  /**
   * The open vault's id (its own UUID). `cerbo://<id>/<uuid>` links are
   * objects of this vault; links naming any other vault are foreign.
   */
  getVaultId?: () => string | null | undefined;
  /** Called when an asset link is clicked. */
  onOpenAsset?: (filename: string) => void;
  /**
   * Called while rendering for a `cerbo:` image whose object the list does
   * not know yet (or knows without a file): an Attachment added outside the
   * editor, say. The image keeps its `cerbo:` src and is marked with
   * `data-cerbo-pending`; reload the list and call `resolvePendingImages`.
   */
  onUnknownObject?: (uuid: string) => void;
}

/** The part of an `<img>` element [`resolvePendingImages`] touches. */
export interface PendingImage {
  getAttribute(name: string): string | null;
  setAttribute(name: string, value: string): void;
  removeAttribute(name: string): void;
  replaceWith?(node: unknown): void;
}

/**
 * Give the `cerbo:` images marked `data-cerbo-pending` in an already rendered
 * preview the file the object list now has for them, in place: no re-render,
 * so scroll and click handlers stay. Returns how many it resolved; images whose
 * object still has no file stay pending.
 */
export function resolvePendingImages(
  surface: { querySelectorAll(selector: string): Iterable<PendingImage> | ArrayLike<PendingImage> },
  objects: VaultObject[],
  makePlaceholder?: (label: string, alt: string, uuid: string) => unknown,
): number {
  let resolved = 0;
  for (const img of Array.from(surface.querySelectorAll('img[data-cerbo-pending]'))) {
    const uuid = img.getAttribute('data-cerbo-pending');
    const object = objects.find((o) => o.uuid === uuid);
    // The list now knows it, but its bytes were never downloaded: the
    // not-downloaded placeholder takes the image's place.
    if (uuid && object?.notDownloaded && makePlaceholder && img.replaceWith) {
      const alt = img.getAttribute('alt') ?? '';
      img.replaceWith(makePlaceholder(notDownloadedLabel(alt || object.title), alt, uuid));
      resolved += 1;
      continue;
    }
    const file = object?.file;
    if (!uuid || !file) continue;
    img.setAttribute('src', convertFileSrc(file));
    img.setAttribute('data-cerbo-uuid', uuid);
    img.removeAttribute('data-cerbo-pending');
    resolved += 1;
  }
  return resolved;
}

/** The text a not-downloaded attachment shows in place of its image. */
export function notDownloadedLabel(name: string): string {
  return `${name || 'Attachment'}: not downloaded`;
}

/** The tooltip of a not-downloaded attachment. */
export const NOT_DOWNLOADED_TITLE = 'Not downloaded: its bytes are still on the LFS server; the next sync downloads it';

/** The part of an element [`resolveDownloadedAttachments`] touches. */
export interface NotDownloadedElement {
  tagName: string;
  getAttribute(name: string): string | null;
  removeAttribute(name: string): void;
  classList: { remove(...tokens: string[]): void };
  replaceWith(node: unknown): void;
}

/**
 * Show the attachments marked `data-cerbo-not-downloaded` in an already
 * rendered preview whose bytes the object list now has (a sync downloaded
 * them), in place: a placeholder becomes its image, a link loses its mark.
 * `makeImage` builds the `<img>` (the document's, in the app). Returns how
 * many it resolved.
 */
export function resolveDownloadedAttachments(
  surface: { querySelectorAll(selector: string): Iterable<NotDownloadedElement> | ArrayLike<NotDownloadedElement> },
  objects: VaultObject[],
  makeImage: (src: string, alt: string, uuid: string) => unknown,
): number {
  let resolved = 0;
  for (const el of Array.from(surface.querySelectorAll('[data-cerbo-not-downloaded]'))) {
    const uuid = el.getAttribute('data-cerbo-not-downloaded');
    const object = objects.find((o) => o.uuid === uuid);
    if (!uuid || !object || object.notDownloaded || !object.file) continue;
    if (el.getAttribute('data-cerbo-image') === 'true') {
      el.replaceWith(makeImage(convertFileSrc(object.file), el.getAttribute('data-alt') ?? '', uuid));
    } else {
      el.removeAttribute('data-cerbo-not-downloaded');
      el.removeAttribute('title');
      el.classList.remove('cerbo-not-downloaded');
    }
    resolved += 1;
  }
  return resolved;
}

export function wikilinkPlugin(options: WikilinkPluginOptions): Plugin {
  return {
    // ── 1. Remark transformer: parse [[...]] into wikilink nodes ──────────────
    transformers: [
      {
        execution: 'sync',
        type: 'remark',
        transform({ processor }) {
          processor.use(() => (tree: MdastRoot) => {
            findAndReplace(tree, [
              [
                /(!?)\[\[([^\]]+)\]\]/g,
                ((_match: string, isImage: string, title: string) => {
                  const slug = titleToSlug(title);
                  
                  if (isImage) {
                    // Handle ![[...]] as an image/asset preview
                    const isActualImage = /\.(png|jpe?g|gif|svg|webp)$/i.test(title);
                    if (isActualImage) {
                      return {
                        type: 'image',
                        url: `assets/${title}`,
                        alt: title,
                        data: {
                          hProperties: {
                            'data-wikilink-asset': 'true'
                          }
                        }
                      };
                    } else {
                      // Fallback to a link if it's not an image
                      return {
                        type: 'wikilink',
                        value: title,
                        data: {
                          hName: 'a',
                          hProperties: {
                            'data-asset': 'true',
                            'data-asset-filename': title,
                            href: '#',
                            class: 'asset-link',
                          },
                          hChildren: [{ type: 'text', value: `📎 ${title}` }],
                        },
                      };
                    }
                  }

                  return {
                    type: 'wikilink',
                    value: title,
                    data: {
                      hName: 'a',
                      hProperties: {
                        'data-wikilink': 'true',
                        'data-wikilink-title': title,
                        'data-wikilink-slug': slug,
                        class: 'wikilink',
                      },
                      hChildren: [{ type: 'text', value: title }],
                    },
                  };
                }) as unknown as ReplaceFunction,
              ],
            ]);
          });
        },
      },

      // ── 2. Rehype transformer: apply resolved/broken and handle assets ───────
      {
        execution: 'sync',
        type: 'rehype',
        transform({ processor }) {
          processor.use(() => (tree: HastRoot) => {
            const pages = options.getPages();
            // Fetch once per render
            const vaultPath = options.getVaultPath();
            const currentSlug = options.getSlug();
            const vaultId = options.getVaultId?.() ?? null;
            // Read lazily: only pages with cerbo: images need the object list.
            let vaultObjects: VaultObject[] | undefined;

            visit(tree, 'element', (node: Element) => {
              // Wikilinks (legacy format)
              if (
                node.tagName === 'a' &&
                node.properties?.['data-wikilink'] === 'true'
              ) {
                const linkTitle = node.properties['data-wikilink-title'] as string;
                const resolved = pages.includes(linkTitle);
                node.properties['data-wikilink-resolved'] = String(resolved);
                node.properties.class = `wikilink ${resolved ? 'wikilink-resolved' : 'wikilink-broken'}`;
                node.properties.href = '#';
                if (!resolved) {
                  console.debug('[wikilink-plugin] unresolved legacy wikilink:', linkTitle);
                }
              }

              // Cerbo Links: `cerbo:///<uuid>` and `cerbo://<this vault>/<uuid>`
              // open the object; `cerbo://<other vault>/<uuid>` stays a link
              // but is marked foreign (design D5). The href is kept as written.
              if (node.tagName === 'a') {
                const href = node.properties?.href;
                if (typeof href === 'string' && href.startsWith('cerbo:')) {
                  const uuid = objectUuidInVault(href, vaultId);
                  if (uuid) {
                    node.properties['data-cerbo-link'] = 'true';
                    node.properties['data-cerbo-uuid'] = uuid;
                    node.properties.class = 'cerbo-link';
                    // A link to an attachment whose bytes were never
                    // downloaded says so (spec `vault-git-lfs`).
                    const object = (vaultObjects ??= options.getVaultObjects()).find((o) => o.uuid === uuid);
                    if (object?.notDownloaded) {
                      node.properties['data-cerbo-not-downloaded'] = uuid;
                      node.properties.class = 'cerbo-link cerbo-not-downloaded';
                      node.properties.title = NOT_DOWNLOADED_TITLE;
                    }
                  } else if (isForeignObjectUri(href, vaultId)) {
                    node.properties['data-cerbo-foreign'] = 'true';
                    node.properties.class = 'cerbo-link cerbo-link-foreign';
                  }
                }
              }

              // Asset Links
              if (node.tagName === 'a') {
                const href = node.properties?.href as string;
                if (href && (href.startsWith('assets/') || href.startsWith('./assets/'))) {
                  const cleanPath = href.startsWith('./') ? href.slice(2) : href;
                  const encodedFilename = cleanPath.replace('assets/', '');
                  let filename = encodedFilename;
                  try {
                    filename = decodeURIComponent(encodedFilename);
                  } catch (_) {}

                  node.properties['data-asset'] = 'true';
                  node.properties['data-asset-filename'] = filename;
                  node.properties.href = '#';
                }
              }

              // Images
              if (node.tagName === 'img') {
                const src = node.properties?.src as string;
                const objectUuid = typeof src === 'string' ? objectUuidInVault(src, vaultId) : null;
                if (objectUuid) {
                  // `![name](cerbo:///<uuid>)`: an Attachment object's file, at
                  // the path the backend lists for it. The vault layout lives
                  // in the backend only (flatten-vault-layout D1). An object
                  // the list has not caught up with keeps its `cerbo:` src and
                  // asks for a reload (`onUnknownObject`).
                  const object = (vaultObjects ??= options.getVaultObjects()).find((o) => o.uuid === objectUuid);
                  if (object?.notDownloaded) {
                    // Its file holds only the LFS pointer: never shown as the
                    // image (spec `vault-git-lfs` "Missing attachment
                    // content"); a placeholder says it is not downloaded.
                    const alt = typeof node.properties?.alt === 'string' ? node.properties.alt : '';
                    node.tagName = 'span';
                    node.properties = {
                      class: 'cerbo-not-downloaded',
                      'data-cerbo-not-downloaded': objectUuid,
                      'data-cerbo-image': 'true',
                      'data-alt': alt,
                      title: NOT_DOWNLOADED_TITLE,
                    };
                    node.children = [{ type: 'text', value: notDownloadedLabel(alt || object.title) }];
                    return;
                  }
                  if (object?.file) {
                    node.properties.src = convertFileSrc(object.file);
                    node.properties['data-cerbo-uuid'] = objectUuid;
                  } else {
                    node.properties['data-cerbo-pending'] = objectUuid;
                    options.onUnknownObject?.(objectUuid);
                  }
                }
                if (src && (src.startsWith('assets/') || src.startsWith('./assets/'))) {
                  if (vaultPath && currentSlug) {
                    const cleanPath = src.startsWith('./') ? src.slice(2) : src;
                    const encodedFilename = cleanPath.replace('assets/', '');
                    let filename = encodedFilename;
                    try {
                      filename = decodeURIComponent(encodedFilename);
                    } catch (_) {}
                    
                    const base = vaultPath.endsWith('/') ? vaultPath.slice(0, -1) : vaultPath;
                    const fullPath = `${base}/${currentSlug}/assets/${filename}`;
                    node.properties.src = convertFileSrc(fullPath);
                  }
                }
              }
            });
          });
        },
      },
    ],

    // ── 3. Autocomplete component injected into the editor input area ─────────
    components: [
      {
        component: WikilinkAutocomplete as any,
        props: { getVaultObjects: options.getVaultObjects, getPagePaths: options.getPagePaths } as any,
        parent: 'input',
      },
    ],
  };
}

export function previewTaskListPlugin(): Plugin {
  return {
    transformers: [
      {
        execution: 'sync',
        type: 'rehype',
        transform({ processor }) {
          processor.use(() => (tree: HastRoot) => {
            let taskIndex = 0;

            visit(tree, 'element', (node: Element) => {
              if (node.tagName !== 'li') return;

              // hast keeps the class in `className` (an array); `class` only
              // when a plugin set it by hand.
              const className = node.properties?.className ?? node.properties?.class;
              const classValue = Array.isArray(className) ? className.join(' ') : String(className ?? '');
              const isTaskItem = classValue.includes('task-list-item') || classValue.includes('contains-task-list');
              if (!isTaskItem) return;

              // Zero-based, as `toggleTaskListItemAtIndex` counts.
              const index = String(taskIndex);
              node.properties['data-task-list-item'] = 'true';
              node.properties['data-task-list-index'] = index;
              taskIndex += 1;

              visit(node, 'element', (child: Element) => {
                if (child.tagName !== 'input') return;
                const type = child.properties?.type;
                if (type !== 'checkbox') return;

                if ('disabled' in child.properties) {
                  delete child.properties.disabled;
                }
                child.properties.tabIndex = 0;
                child.properties.value = index;
                child.properties['data-task-list-checkbox'] = 'true';
                child.properties['data-task-list-index'] = node.properties['data-task-list-index'];
                child.properties.class = 'task-list-checkbox';
              });
            });
          });
        },
      },
    ],
  };
}

/** Attach a click listener to the preview container to handle wikilink clicks. */
export function attachPreviewClickHandler(
  previewEl: HTMLElement,
  options: Pick<WikilinkPluginOptions, 'onNavigate' | 'onCreate' | 'onOpenAsset'> & {
    onResolveCerboLink?: (uuid: string) => Promise<void>;
    /** Called for a click on a link to an object of another vault. */
    onForeignCerboLink?: (href: string) => void;
  },
): () => void {
  function handler(ev: MouseEvent) {
    const target = (ev.target as HTMLElement | null)?.closest?.('a');
    if (!target) return;

    // Handle External Links
    const href = target.getAttribute('href');
    if (href && (href.startsWith('http://') || href.startsWith('https://'))) {
      ev.preventDefault();
      openUrl(href).catch((err) => console.error('Failed to open external URL:', err));
      return;
    }

    // Nothing else may navigate the webview: an unhandled `cerbo:`, relative
    // or other link would replace the app with "The URL can't be shown".
    ev.preventDefault();

    // In-page anchors (heading links) still scroll, without touching the URL.
    if (href && href.length > 1 && href.startsWith('#')) {
      let id = href.slice(1);
      try {
        id = decodeURIComponent(id);
      } catch (_) {}
      target.ownerDocument?.getElementById(id)?.scrollIntoView?.();
      return;
    }

    // Handle Cerbo Links
    if (target.hasAttribute('data-cerbo-foreign')) {
      options.onForeignCerboLink?.(href ?? '');
      return;
    }
    if (target.hasAttribute('data-cerbo-link')) {
      const uuid = target.getAttribute('data-cerbo-uuid');
      if (uuid && options.onResolveCerboLink) {
        options.onResolveCerboLink(uuid).catch((err) => {
          console.error('Failed to resolve cerbo link:', err);
        });
      }
      return;
    }

    // Handle Wikilinks
    if (target.hasAttribute('data-wikilink')) {
      const title = target.getAttribute('data-wikilink-title') ?? '';
      const resolved = target.getAttribute('data-wikilink-resolved') === 'true';
      if (resolved) {
        options.onNavigate(title);
      } else {
        options.onCreate(title);
      }
      return;
    }

    // Handle Assets
    if (target.hasAttribute('data-asset')) {
      const filename = target.getAttribute('data-asset-filename');
      if (filename && options.onOpenAsset) {
        options.onOpenAsset(filename);
      }
      return;
    }
  }
  previewEl.addEventListener('click', handler);
  return () => previewEl.removeEventListener('click', handler);
}

export function attachTaskListClickHandler(
  previewEl: HTMLElement,
  options: { onToggleTask: (index: number, checked: boolean) => void },
): () => void {
  const itemHandlers = new Map<HTMLElement, (ev: MouseEvent) => void>();
  const checkboxHandlers = new Map<HTMLInputElement, (ev: Event) => void>();

  const syncHandlers = () => {
    const items = Array.from(previewEl.querySelectorAll('.task-list-item')) as HTMLElement[];
    const next = new Set(items);

    console.debug('[task-list] syncing inputs', {
      count: items.length,
      previewEl,
    });

    for (const item of items) {
      if (itemHandlers.has(item)) continue;

      const input =
        (item.querySelector(':scope > input[type="checkbox"]') as HTMLInputElement | null) ??
        (item.querySelector('input[type="checkbox"]') as HTMLInputElement | null);
      if (!input) continue;

      if (input.disabled) {
        console.debug('[task-list] enabling disabled input', { input });
        input.disabled = false;
        input.removeAttribute('disabled');
      }

      if (!checkboxHandlers.has(input)) {
        const checkboxHandler = (ev: Event) => {
          const index = Number(input.value);
          if (Number.isNaN(index)) return;

          ev.stopPropagation();
          if ('stopImmediatePropagation' in ev) ev.stopImmediatePropagation();

          console.debug('[task-list] checkbox change', {
            type: ev.type,
            index,
            checked: input.checked,
            value: input.value,
            item,
            input,
          });

          options.onToggleTask(index, input.checked);
        };

        checkboxHandlers.set(input, checkboxHandler);
        input.addEventListener('change', checkboxHandler);
        console.debug('[task-list] change handler attached to checkbox', input);
      }

      const handler = (ev: MouseEvent) => {
        const index = Number(input.value);
        if (Number.isNaN(index)) return;

        console.debug('[task-list] item click', {
          type: ev.type,
          index,
          checked: input.checked,
          value: input.value,
          item,
          input,
        });

        ev.stopPropagation();
        if ('stopImmediatePropagation' in ev) ev.stopImmediatePropagation();

        if (ev.target !== input) {
          console.debug('[task-list] forwarding click to checkbox', { index, input });
          input.click();
        }
      };

      itemHandlers.set(item, handler);
      item.addEventListener('click', handler);
      console.debug('[task-list] handler attached to item', item);
    }

    for (const [item, handler] of itemHandlers) {
      if (next.has(item)) continue;

      item.removeEventListener('click', handler);
      itemHandlers.delete(item);
      console.debug('[task-list] handler detached from item', item);
    }

    for (const [input, handler] of checkboxHandlers) {
      const stillPresent = items.some((item) => item.contains(input));
      if (stillPresent) continue;

      input.removeEventListener('change', handler);
      checkboxHandlers.delete(input);
      console.debug('[task-list] change handler detached from checkbox', input);
    }
  };

  const observer = new MutationObserver(() => syncHandlers());
  observer.observe(previewEl, { childList: true, subtree: true });

  syncHandlers();
  console.debug('[task-list] handler attached to element', previewEl);
  return () => {
    observer.disconnect();
    for (const [item, handler] of itemHandlers) {
      item.removeEventListener('click', handler);
    }
    for (const [input, handler] of checkboxHandlers) {
      input.removeEventListener('change', handler);
    }
    itemHandlers.clear();
    checkboxHandlers.clear();
    console.debug('[task-list] handler detached from element', previewEl);
  };
}
