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
import { parseCerboUri } from '../cerbo-uri';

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
    // The language class names the block in its header (see `codeBlocks`).
    extensions: [mermaidPlugin(), code({ theme: THEME, addLanguageClass: true } as Parameters<typeof code>[0])],
  });
  return instance;
}

export type LinkTarget =
  | { kind: 'external'; url: string }
  /**
   * An object of a vault: a page, an attachment, a view, or the vocabulary
   * that holds a term. `vault` is null for the open vault.
   */
  | { kind: 'object'; vault: string | null; uuid: string }
  | { kind: 'anchor'; id: string }
  | { kind: 'none' };

/** What a click on a link in a message should do. */
export function linkTarget(href: string | null, vaultId: string | null | undefined): LinkTarget {
  if (!href) return { kind: 'none' };
  if (/^(https?|mailto):/i.test(href)) return { kind: 'external', url: href };
  if (href.startsWith('#') && href.length > 1) return { kind: 'anchor', id: href.slice(1) };
  const uri = parseCerboUri(href);
  if (uri?.kind === 'object' || uri?.kind === 'term') {
    const vault = uri.vault === null || uri.vault === vaultId?.toLowerCase() ? null : uri.vault;
    return { kind: 'object', vault, uuid: uri.uuid };
  }
  return { kind: 'none' };
}

/**
 * Handles clicks on links inside `node`: web links open in the browser,
 * `cerbo:` links open the object (switching vault when it is another one),
 * nothing navigates the app.
 */
export function linkAction(
  node: HTMLElement,
  options: {
    vaultId: () => string | null | undefined;
    /** Open object `uuid` of vault `vault` (null: the open vault). */
    openObject: (vault: string | null, uuid: string) => unknown;
  },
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
      case 'object':
        void options.openObject(target.vault, target.uuid);
        break;
      case 'anchor':
        node.ownerDocument.getElementById(target.id)?.scrollIntoView?.();
        break;
    }
  }
  node.addEventListener('click', onClick);
  return { destroy: () => node.removeEventListener('click', onClick) };
}

const COPY_ICON =
  '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/></svg>';
const CHECK_ICON =
  '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5"/></svg>';

/** The language of a code block from its `language-*` class, or ''. */
export function codeLanguage(pre: Element): string {
  const code = pre.querySelector('code');
  for (const cls of [...(code?.classList ?? []), ...pre.classList]) {
    if (cls.startsWith('language-')) return cls.slice('language-'.length);
  }
  return '';
}

/**
 * Gives every code block inside `node` a header with its language and a Copy
 * button, again whenever the rendered HTML is replaced. The buttons are added
 * here, after sanitizing, because the agent's HTML may not carry any.
 */
export function codeBlocks(node: HTMLElement) {
  function decorate() {
    for (const pre of node.querySelectorAll<HTMLPreElement>('pre')) {
      if (pre.parentElement?.classList.contains('code-block')) continue;
      const doc = node.ownerDocument;
      const wrap = doc.createElement('div');
      wrap.className = 'code-block';
      const head = doc.createElement('div');
      head.className = 'code-head';
      const lang = doc.createElement('span');
      lang.className = 'code-lang';
      lang.textContent = codeLanguage(pre);
      const btn = doc.createElement('button');
      btn.type = 'button';
      btn.className = 'code-copy';
      btn.dataset.testid = 'agent-code-copy';
      btn.title = 'Copy code';
      btn.setAttribute('aria-label', 'Copy code');
      btn.innerHTML = COPY_ICON;
      btn.addEventListener('click', (ev) => {
        ev.stopPropagation();
        navigator.clipboard
          .writeText(pre.textContent ?? '')
          .then(() => {
            btn.innerHTML = CHECK_ICON;
            btn.title = 'Copied';
            setTimeout(() => {
              btn.innerHTML = COPY_ICON;
              btn.title = 'Copy code';
            }, 1500);
          })
          .catch((e) => console.error('[agent] copy failed', e));
      });
      head.append(lang, btn);
      pre.replaceWith(wrap);
      wrap.append(head, pre);
    }
  }
  decorate();
  const observer = new MutationObserver(decorate);
  observer.observe(node, { childList: true, subtree: true });
  return { destroy: () => observer.disconnect() };
}
