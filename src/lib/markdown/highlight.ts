/**
 * Code highlighting for the preview (change `replace-carta-editor`, design
 * D6): one shiki highlighter made on first use, languages loaded on demand,
 * and a cache of the highlighted HTML by theme, language and code, so that an
 * edited page re-renders without colouring its unchanged blocks again.
 */
import type { HighlighterCore } from 'shiki/core';

export const THEMES = { light: 'material-theme-lighter', dark: 'material-theme-palenight' } as const;
export type CodeTheme = keyof typeof THEMES;

const CACHE_SIZE = 500;
const cache = new Map<string, string | null>();

function key(theme: CodeTheme, lang: string, code: string): string {
  return `${theme}\0${lang}\0${code}`;
}

function remember(k: string, html: string | null) {
  cache.delete(k);
  cache.set(k, html);
  if (cache.size > CACHE_SIZE) cache.delete(cache.keys().next().value!);
}

/** The finished HTML of a block, when it was highlighted before. `null` is a language shiki does not know. */
export function cachedHighlight(theme: CodeTheme, lang: string, code: string): string | null | undefined {
  return cache.get(key(theme, lang, code));
}

export function clearHighlightCache(): void {
  cache.clear();
}

let highlighter: Promise<HighlighterCore> | null = null;
const languages = new Map<string, Promise<boolean>>();

function loadHighlighter(): Promise<HighlighterCore> {
  highlighter ??= (async () => {
    const [{ createHighlighterCore }, { createOnigurumaEngine }, { bundledThemes }] = await Promise.all([
      import('shiki/core'),
      import('shiki/engine/oniguruma'),
      import('shiki/themes'),
    ]);
    return createHighlighterCore({
      engine: createOnigurumaEngine(import('shiki/wasm')),
      themes: [bundledThemes[THEMES.light], bundledThemes[THEMES.dark]],
    });
  })();
  return highlighter;
}

/** Loads the grammar of `lang` once; false for a language shiki does not bundle. */
function loadLanguage(shiki: HighlighterCore, lang: string): Promise<boolean> {
  let loaded = languages.get(lang);
  if (!loaded) {
    loaded = import('shiki/langs').then(async ({ bundledLanguages }) => {
      const input = (bundledLanguages as Record<string, Parameters<HighlighterCore['loadLanguage']>[0]>)[lang];
      if (!input) return false;
      await shiki.loadLanguage(input);
      return true;
    });
    languages.set(lang, loaded);
  }
  return loaded;
}

/**
 * The `<pre class="shiki">` HTML of `code`, or null when the language is
 * unknown or the grammar fails. Cached by theme, language and code.
 */
export async function highlightCode(theme: CodeTheme, lang: string, code: string): Promise<string | null> {
  const k = key(theme, lang, code);
  if (cache.has(k)) return cache.get(k)!;
  let html: string | null = null;
  try {
    const shiki = await loadHighlighter();
    if (await loadLanguage(shiki, lang.toLowerCase())) {
      html = shiki.codeToHtml(code, { lang: lang.toLowerCase(), theme: THEMES[theme] });
    }
  } catch (err) {
    console.error('[highlight]', lang, err);
  }
  remember(k, html);
  return html;
}
