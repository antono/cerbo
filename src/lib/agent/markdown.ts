/**
 * Markdown for the agent's messages: GFM (tables, task lists), images,
 * highlighted code and mermaid diagrams. The agent's text is not trusted, so
 * the HTML is sanitized; links never navigate the webview (see `linkAction`).
 */

import { Carta } from 'carta-md';
import { code } from '@cartamd/plugin-code';
import DOMPurify from 'dompurify';
import { openUrl } from '@tauri-apps/plugin-opener';
import { mermaidPlugin } from '../mermaid-plugin';
import { objectUuidInVault } from '../cerbo-uri';

const THEME = { light: 'material-theme-lighter', dark: 'material-theme-palenight' } as const;

let instance: Carta | null = null;

let purifier: ReturnType<typeof DOMPurify> | null = null;

/** A DOMPurify of our own: its hook must not leak into other users. */
function agentPurifier(): ReturnType<typeof DOMPurify> {
  if (purifier) return purifier;
  purifier = DOMPurify(window);
  // Shiki colours code with inline styles; nothing else may carry one.
  purifier.addHook('uponSanitizeAttribute', (node, data) => {
    if (data.attrName === 'style' && !(node as Element).closest?.('pre.shiki')) data.keepAttr = false;
  });
  return purifier;
}

export function sanitizeAgentHtml(html: string): string {
  return agentPurifier().sanitize(html, {
    // No forms, frames or style sheets from the agent; images and tables stay.
    FORBID_TAGS: ['style', 'form', 'button', 'textarea', 'select', 'iframe'],
    // DOMPurify's default list plus `cerbo:` page links and `asset:` images.
    ALLOWED_URI_REGEXP: /^(?:(?:https?|mailto|tel|cerbo|asset):|[^a-z]|[a-z+.\-]+(?:[^a-z+.\-:]|$))/i,
  });
}

/** One Carta for every message, made on first use. */
export function agentCarta(): Carta {
  instance ??= new Carta({
    sanitizer: sanitizeAgentHtml,
    theme: THEME,
    shikiOptions: { themes: [THEME.light, THEME.dark] },
    extensions: [mermaidPlugin(), code({ theme: THEME })],
  });
  return instance;
}

export type LinkTarget =
  | { kind: 'external'; url: string }
  | { kind: 'page'; uuid: string }
  | { kind: 'anchor'; id: string }
  | { kind: 'none' };

/** What a click on a link in a message should do. */
export function linkTarget(href: string | null, vaultId: string | null | undefined): LinkTarget {
  if (!href) return { kind: 'none' };
  if (/^(https?|mailto):/i.test(href)) return { kind: 'external', url: href };
  if (href.startsWith('#') && href.length > 1) return { kind: 'anchor', id: href.slice(1) };
  const uuid = objectUuidInVault(href, vaultId);
  if (uuid) return { kind: 'page', uuid };
  return { kind: 'none' };
}

/**
 * Handles clicks on links inside `node`: web links open in the browser,
 * links to pages of this vault open the page, nothing navigates the app.
 */
export function linkAction(
  node: HTMLElement,
  options: { vaultId: () => string | null | undefined; openPage: (uuid: string) => unknown },
) {
  function onClick(ev: MouseEvent) {
    const a = (ev.target as HTMLElement | null)?.closest?.('a');
    if (!a || !node.contains(a)) return;
    ev.preventDefault();
    const target = linkTarget(a.getAttribute('href'), options.vaultId());
    switch (target.kind) {
      case 'external':
        openUrl(target.url).catch((e) => console.error('Failed to open external URL:', e));
        break;
      case 'page':
        options.openPage(target.uuid);
        break;
      case 'anchor':
        node.ownerDocument.getElementById(target.id)?.scrollIntoView?.();
        break;
    }
  }
  node.addEventListener('click', onClick);
  return { destroy: () => node.removeEventListener('click', onClick) };
}
