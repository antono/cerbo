/**
 * Mermaid diagrams in rendered markdown: notes' preview and the agent's
 * messages.
 *
 * The Carta plugin turns a fenced ```mermaid block into
 * `<div class="mermaid-diagram">source</div>` before syntax highlighting sees
 * it; `observeMermaid` then draws every such block inside a rendered surface,
 * again when the surface's HTML is replaced, and again when the app switches
 * between light and dark. Mermaid itself is loaded on the first diagram.
 */

import type { Plugin } from 'carta-md';
import type { Root as MdastRoot, Code } from 'mdast';
import { visit } from 'unist-util-visit';

export const MERMAID_CLASS = 'mermaid-diagram';

/** The mdast change on its own, for tests. */
export function markMermaidBlocks(tree: MdastRoot): void {
  visit(tree, 'code', (node: Code, index, parent) => {
    if ((node.lang ?? '').trim().toLowerCase() !== 'mermaid' || !parent || index === undefined) return;
    // A node type of our own: the `code` handler would wrap any element in <pre>,
    // while an unknown node becomes exactly the element its data names.
    const diagram = {
      type: 'mermaidDiagram',
      value: node.value,
      position: node.position,
      data: {
        hName: 'div',
        hProperties: { className: [MERMAID_CLASS] },
        hChildren: [{ type: 'text', value: node.value }],
      },
    };
    parent.children.splice(index, 1, diagram as unknown as Code);
  });
}

export function mermaidPlugin(): Plugin {
  return {
    transformers: [
      {
        execution: 'sync',
        type: 'remark',
        transform({ processor }) {
          processor.use(() => (tree: MdastRoot) => markMermaidBlocks(tree));
        },
      },
    ],
  };
}

type MermaidApi = typeof import('mermaid').default;

let api: Promise<MermaidApi> | null = null;
let initializedTheme: string | null = null;
/** Mermaid keeps global state while it draws: one diagram at a time. */
let queue: Promise<unknown> = Promise.resolve();
let counter = 0;

function loadMermaid(): Promise<MermaidApi> {
  api ??= import('mermaid').then((m) => m.default);
  return api;
}

function currentTheme(): 'dark' | 'default' {
  return document.documentElement.classList.contains('dark') ? 'dark' : 'default';
}

type Drawn = { svg: string } | { error: string };

/**
 * Finished drawings by theme and source. Carta replaces the whole HTML on
 * every render (twice per page, and on every chunk while the agent streams):
 * a cached diagram is put back at once instead of flickering through its source.
 */
const drawn = new Map<string, Drawn>();
const CACHE_SIZE = 200;

function remember(key: string, result: Drawn) {
  drawn.delete(key);
  drawn.set(key, result);
  if (drawn.size > CACHE_SIZE) drawn.delete(drawn.keys().next().value!);
}

async function draw(source: string, theme: string): Promise<Drawn> {
  const mermaid = await loadMermaid();
  if (initializedTheme !== theme) {
    mermaid.initialize({ startOnLoad: false, securityLevel: 'strict', theme: theme as 'dark' | 'default' });
    initializedTheme = theme;
  }
  const id = `cerbo-mermaid-${++counter}`;
  try {
    return { svg: (await mermaid.render(id, source)).svg };
  } catch (err) {
    // Mermaid leaves its scratch element behind on a parse error.
    document.getElementById(`d${id}`)?.remove();
    document.getElementById(id)?.remove();
    return { error: err instanceof Error ? err.message : String(err) };
  }
}

function show(el: HTMLElement, source: string, result: Drawn) {
  if ('svg' in result) {
    el.innerHTML = result.svg;
    el.removeAttribute('data-mermaid-error');
    return;
  }
  el.setAttribute('data-mermaid-error', '');
  const message = document.createElement('div');
  message.className = 'mermaid-error-message';
  message.textContent = `Mermaid: ${result.error}`;
  const pre = document.createElement('pre');
  pre.textContent = source;
  el.replaceChildren(message, pre);
}

/** Draws the diagrams in `root` that are new or drawn for another theme. */
export function renderMermaidIn(root: HTMLElement): Promise<void> {
  const theme = currentTheme();
  const jobs: Promise<unknown>[] = [];
  for (const el of root.querySelectorAll<HTMLElement>(`.${MERMAID_CLASS}`)) {
    if (el.dataset.mermaidTheme === theme) continue;
    // The source survives drawing in a data attribute (the text is replaced by the SVG).
    const source = el.dataset.mermaidSource ?? el.textContent ?? '';
    el.dataset.mermaidSource = source;
    el.dataset.mermaidTheme = theme;
    if (!source.trim()) continue;
    const key = `${theme}\n${source}`;
    const cached = drawn.get(key);
    if (cached) {
      show(el, source, cached);
      continue;
    }
    queue = queue
      .then(async () => {
        const result = drawn.get(key) ?? (await draw(source, theme));
        remember(key, result);
        // The element may have been replaced or redrawn for another theme meanwhile.
        if (el.isConnected && el.dataset.mermaidTheme === theme) show(el, source, result);
      })
      .catch((e) => console.error('[mermaid]', e));
    jobs.push(queue);
  }
  return Promise.all(jobs).then(() => undefined);
}

/**
 * Keeps the diagrams in `root` drawn while its content changes and the theme
 * switches. Returns the cleanup.
 */
export function observeMermaid(root: HTMLElement): () => void {
  let scheduled = false;
  const schedule = () => {
    if (scheduled) return;
    scheduled = true;
    requestAnimationFrame(() => {
      scheduled = false;
      void renderMermaidIn(root);
    });
  };
  const content = new MutationObserver((records) => {
    // Our own SVG insertions also mutate the tree; only new blocks matter.
    // At once, not on the next frame: a cached diagram is back before paint.
    if (records.some((r) => [...r.addedNodes].some(hasUndrawnDiagram))) void renderMermaidIn(root);
  });
  content.observe(root, { childList: true, subtree: true });
  const theme = new MutationObserver(schedule);
  theme.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
  schedule();
  return () => {
    content.disconnect();
    theme.disconnect();
  };
}

function hasUndrawnDiagram(node: Node): boolean {
  if (!(node instanceof HTMLElement)) return false;
  if (node.classList.contains(MERMAID_CLASS)) return !node.dataset.mermaidTheme;
  return node.querySelector(`.${MERMAID_CLASS}:not([data-mermaid-theme])`) !== null;
}

/** Svelte action form of `observeMermaid`. */
export function mermaid(node: HTMLElement) {
  return { destroy: observeMermaid(node) };
}
