/**
 * Lazy highlighting of the code blocks in the preview (design D6).
 *
 * `pre[data-lang]` blocks stay plain text until they come within a viewport
 * of the view; then they are queued and coloured in idle chunks of at most
 * 8 ms, so opening a page with hundreds of blocks never blocks a frame. A
 * theme change recolours the blocks that are near the view at once and lets
 * the others follow when they come near.
 *
 * `createLazyHighlighter` holds the logic over any element type with its
 * browser parts injected, so that it is tested without a DOM; `observeCode`
 * is the DOM form the preview uses.
 */
import { cachedHighlight, highlightCode, type CodeTheme } from './highlight';

export const CHUNK_MS = 8;

export interface ObserverLike<T> {
  observe(el: T): void;
  unobserve(el: T): void;
  disconnect(): void;
}

export interface LazyDeps<T> {
  /** An observer that reports `(element, isNearView)` changes. */
  createObserver(onChange: (changes: { el: T; near: boolean }[]) => void): ObserverLike<T>;
  /** Runs `work` when the page is idle. `work` gets a function that says whether time is left in this chunk. */
  idle(work: (hasTime: () => boolean) => void): void;
  /** The highlighted `pre` HTML, or null. */
  highlight(theme: CodeTheme, lang: string, code: string): Promise<string | null>;
  /** The same from the cache, when it is there. */
  cached(theme: CodeTheme, lang: string, code: string): string | null | undefined;
  theme(): CodeTheme;
  /** Where the block's language and source are read from. */
  read(el: T): { lang: string; code: string };
  /** Puts highlighted HTML into the block. */
  apply(el: T, html: string, theme: CodeTheme): void;
  isConnected(el: T): boolean;
}

export interface LazyHighlighter<T> {
  /** Starts to watch a block. */
  track(el: T): void;
  /** The theme changed: recolour what is near the view. */
  themeChanged(): void;
  /** Resolves when the queue is empty (for tests). */
  settled(): Promise<void>;
  destroy(): void;
}

export function createLazyHighlighter<T extends object>(deps: LazyDeps<T>): LazyHighlighter<T> {
  const near = new Set<T>();
  /** The theme each block shows; a block is stale when this differs from the current theme. */
  const shown = new WeakMap<T, CodeTheme>();
  const sources = new WeakMap<T, { lang: string; code: string }>();
  const queue = new Set<T>();
  const tracked = new Set<T>();
  let draining: Promise<void> | null = null;
  let destroyed = false;

  const observer = deps.createObserver((changes) => {
    for (const { el, near: isNear } of changes) {
      if (!deps.isConnected(el)) {
        near.delete(el);
        queue.delete(el);
        tracked.delete(el);
        observer.unobserve(el);
        continue;
      }
      if (isNear) {
        near.add(el);
        if (shown.get(el) !== deps.theme()) enqueue(el);
      } else {
        near.delete(el);
        queue.delete(el);
      }
    }
  });

  function enqueue(el: T) {
    queue.add(el);
    if (!draining) {
      draining = drain().finally(() => (draining = null));
    }
  }

  function nextChunk(): Promise<() => boolean> {
    return new Promise((resolve) => deps.idle(resolve));
  }

  async function drain(): Promise<void> {
    while (queue.size && !destroyed) {
      const hasTime = await nextChunk();
      while (queue.size && !destroyed && hasTime()) {
        const el = queue.values().next().value as T;
        queue.delete(el);
        if (!deps.isConnected(el)) continue;
        const theme = deps.theme();
        const source = sources.get(el)!;
        const html = deps.cached(theme, source.lang, source.code) ?? (await deps.highlight(theme, source.lang, source.code));
        // Replaced or recoloured for another theme while the highlighter worked.
        if (destroyed || !deps.isConnected(el) || theme !== deps.theme()) {
          if (deps.isConnected(el) && near.has(el)) queue.add(el);
          continue;
        }
        if (html) deps.apply(el, html, theme);
        shown.set(el, theme);
      }
    }
  }

  return {
    track(el) {
      if (tracked.has(el)) return;
      tracked.add(el);
      sources.set(el, deps.read(el));
      observer.observe(el);
    },
    themeChanged() {
      for (const el of near) if (shown.get(el) !== deps.theme()) enqueue(el);
    },
    settled: async () => {
      while (draining) await draining;
    },
    destroy() {
      destroyed = true;
      observer.disconnect();
      queue.clear();
      near.clear();
      tracked.clear();
    },
  };
}

/** `requestIdleCallback` in chunks of `CHUNK_MS`; WebKit has none, so a `setTimeout` of 0. */
function browserIdle(work: (hasTime: () => boolean) => void): void {
  if (typeof requestIdleCallback === 'function') {
    requestIdleCallback((deadline) => {
      const end = performance.now() + Math.min(CHUNK_MS, deadline.timeRemaining());
      work(() => performance.now() < end);
    });
    return;
  }
  setTimeout(() => {
    const end = performance.now() + CHUNK_MS;
    work(() => performance.now() < end);
  }, 0);
}

function applyHtml(pre: HTMLElement, html: string, theme: CodeTheme) {
  const template = document.createElement('template');
  template.innerHTML = html;
  const colored = template.content.querySelector('pre');
  const code = pre.querySelector('code');
  const coloredCode = colored?.querySelector('code');
  if (!colored || !code || !coloredCode) return;
  pre.className = colored.className;
  const style = colored.getAttribute('style');
  if (style) pre.setAttribute('style', style);
  code.replaceChildren(...coloredCode.childNodes);
  pre.dataset.highlighted = theme;
}

function currentTheme(): CodeTheme {
  return document.documentElement.classList.contains('dark') ? 'dark' : 'light';
}

const SELECTOR = 'pre[data-lang]';

/**
 * Colours the `pre[data-lang]` blocks inside `root` as they come near the
 * view, also when the preview's HTML is replaced and when the app switches
 * between light and dark. Returns the cleanup.
 */
export function observeCode(root: HTMLElement): () => void {
  const lazy = createLazyHighlighter<HTMLElement>({
    createObserver(onChange) {
      const io = new IntersectionObserver(
        (entries) => onChange(entries.map((e) => ({ el: e.target as HTMLElement, near: e.isIntersecting }))),
        // A viewport of margin above and below.
        { root: scrollParent(root), rootMargin: '100% 0px' },
      );
      return io;
    },
    idle: browserIdle,
    highlight: highlightCode,
    cached: cachedHighlight,
    theme: currentTheme,
    read: (pre) => ({ lang: pre.dataset.lang ?? '', code: pre.querySelector('code')?.textContent ?? '' }),
    apply: applyHtml,
    isConnected: (el) => el.isConnected,
  });

  const scan = (node: ParentNode) => {
    for (const pre of node.querySelectorAll<HTMLElement>(SELECTOR)) lazy.track(pre);
  };
  scan(root);
  const content = new MutationObserver((records) => {
    for (const r of records) {
      for (const added of r.addedNodes) {
        if (!(added instanceof HTMLElement)) continue;
        if (added.matches(SELECTOR)) lazy.track(added);
        else scan(added);
      }
    }
  });
  content.observe(root, { childList: true, subtree: true });
  const theme = new MutationObserver(() => lazy.themeChanged());
  theme.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
  return () => {
    content.disconnect();
    theme.disconnect();
    lazy.destroy();
  };
}

/** The nearest ancestor that scrolls; null (the viewport) when there is none. */
function scrollParent(el: HTMLElement): HTMLElement | null {
  for (let p: HTMLElement | null = el; p; p = p.parentElement) {
    const overflow = getComputedStyle(p).overflowY;
    if (overflow === 'auto' || overflow === 'scroll') return p;
  }
  return null;
}

/** Svelte action form of `observeCode`. */
export function highlightCodeBlocks(node: HTMLElement) {
  return { destroy: observeCode(node) };
}
