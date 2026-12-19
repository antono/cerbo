/**
 * Click handlers of the rendered preview (wikilinks, cerbo links, assets, task
 * boxes) and the vault-object types the preview shares.
 */

import { openUrl } from '@tauri-apps/plugin-opener';
import { isForeignObjectUri, objectUuidInVault } from './cerbo-uri';
import { titleToSlug } from './markdown/cerbo-rules';
import { NOT_DOWNLOADED_TITLE, notDownloadedLabel, type VaultObject } from './markdown/cerbo-images';

// The image helpers moved to `markdown/cerbo-images.ts`; re-exported for the importers that remain.
export {
  NOT_DOWNLOADED_TITLE,
  notDownloadedLabel,
  resolvePendingImages,
  resolveDownloadedAttachments,
  type VaultObject,
  type PendingImage,
  type NotDownloadedElement,
} from './markdown/cerbo-images';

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
