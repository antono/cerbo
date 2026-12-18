import { describe, expect, it, vi } from 'vitest';
import { createLazyHighlighter, type LazyDeps, type ObserverLike } from './lazy-highlight';
import type { CodeTheme } from './highlight';

interface Block {
  lang: string;
  code: string;
  html: string | null;
  connected: boolean;
}

function block(code: string, lang = 'ts'): Block {
  return { lang, code, html: null, connected: true };
}

function setup(options: { chunk?: number } = {}) {
  let theme: CodeTheme = 'light';
  let onChange!: (changes: { el: Block; near: boolean }[]) => void;
  const observed = new Set<Block>();
  const observer: ObserverLike<Block> = {
    observe: (el) => observed.add(el),
    unobserve: (el) => observed.delete(el),
    disconnect: () => observed.clear(),
  };
  const cache = new Map<string, string | null>();
  const highlight = vi.fn(async (t: CodeTheme, lang: string, code: string) => {
    const html = lang === 'nope' ? null : `<pre>${t}:${code}</pre>`;
    cache.set(`${t}\0${lang}\0${code}`, html);
    return html;
  });
  const chunks: (() => void)[] = [];
  const stats = { chunks: 0 };
  const itemsPerChunk = options.chunk ?? Infinity;
  const deps: LazyDeps<Block> = {
    createObserver: (cb) => {
      onChange = cb;
      return observer;
    },
    idle: (work) => {
      stats.chunks++;
      chunks.push(() => {
        let left = itemsPerChunk;
        work(() => left-- > 0);
      });
      // Run on a macrotask, as an idle callback would.
      setTimeout(() => chunks.shift()!(), 0);
    },
    highlight,
    cached: (t, lang, code) => cache.get(`${t}\0${lang}\0${code}`),
    theme: () => theme,
    read: (el) => ({ lang: el.lang, code: el.code }),
    apply: (el, html) => (el.html = html),
    isConnected: (el) => el.connected,
  };
  const lazy = createLazyHighlighter(deps);
  return {
    lazy,
    highlight,
    stats,
    observed,
    setTheme: (t: CodeTheme) => (theme = t),
    see: (...els: Block[]) => onChange(els.map((el) => ({ el, near: true }))),
    leave: (...els: Block[]) => onChange(els.map((el) => ({ el, near: false }))),
  };
}

describe('createLazyHighlighter', () => {
  it('colours nothing until a block comes near the view', async () => {
    const t = setup();
    const a = block('a');
    t.lazy.track(a);
    await t.lazy.settled();
    expect(t.observed.has(a)).toBe(true);
    expect(a.html).toBeNull();
    expect(t.highlight).not.toHaveBeenCalled();

    t.see(a);
    await t.lazy.settled();
    expect(a.html).toBe('<pre>light:a</pre>');
  });

  it('works the queue off in chunks, not all at once', async () => {
    const t = setup({ chunk: 2 });
    const blocks = Array.from({ length: 5 }, (_, i) => block(`c${i}`));
    for (const b of blocks) t.lazy.track(b);
    t.see(...blocks);
    await t.lazy.settled();
    expect(blocks.every((b) => b.html)).toBe(true);
    // Two blocks per chunk: three chunks for five blocks.
    expect(t.stats.chunks).toBe(3);
  });

  it('drops a block that left the view before its turn', async () => {
    const t = setup();
    const a = block('a');
    t.lazy.track(a);
    t.see(a);
    t.leave(a);
    await t.lazy.settled();
    expect(a.html).toBeNull();
  });

  it('skips and forgets a block that left the document', async () => {
    const t = setup();
    const a = block('a');
    t.lazy.track(a);
    a.connected = false;
    t.see(a);
    await t.lazy.settled();
    expect(a.html).toBeNull();
    expect(t.observed.has(a)).toBe(false);
  });

  it('leaves a language that shiki does not know as plain text', async () => {
    const t = setup();
    const a = block('a', 'nope');
    t.lazy.track(a);
    t.see(a);
    await t.lazy.settled();
    expect(a.html).toBeNull();
    // It is not asked for again on the next sight.
    t.leave(a);
    t.see(a);
    await t.lazy.settled();
    expect(t.highlight).toHaveBeenCalledTimes(1);
  });

  it('does not colour a block twice for the same theme', async () => {
    const t = setup();
    const a = block('a');
    t.lazy.track(a);
    t.see(a);
    await t.lazy.settled();
    t.leave(a);
    t.see(a);
    await t.lazy.settled();
    expect(t.highlight).toHaveBeenCalledTimes(1);
  });

  it('recolours only the near blocks on a theme change, the others when they come near', async () => {
    const t = setup();
    const near = block('n');
    const far = block('f');
    t.lazy.track(near);
    t.lazy.track(far);
    t.see(near, far);
    await t.lazy.settled();
    t.leave(far);

    t.setTheme('dark');
    t.lazy.themeChanged();
    await t.lazy.settled();
    expect(near.html).toBe('<pre>dark:n</pre>');
    expect(far.html).toBe('<pre>light:f</pre>');

    t.see(far);
    await t.lazy.settled();
    expect(far.html).toBe('<pre>dark:f</pre>');
  });

  it('stops working after destroy', async () => {
    const t = setup();
    const a = block('a');
    t.lazy.track(a);
    t.lazy.destroy();
    expect(t.observed.size).toBe(0);
  });
});
