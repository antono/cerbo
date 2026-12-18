import { describe, expect, it } from 'vitest';
import { cachedHighlight, clearHighlightCache, highlightCode } from './highlight';

describe('highlightCode', () => {
  it('colours known languages with the theme of the mode and caches the result', async () => {
    clearHighlightCache();
    expect(cachedHighlight('light', 'ts', 'const a = 137;')).toBeUndefined();
    const light = await highlightCode('light', 'ts', 'const a = 137;');
    expect(light).toContain('class="shiki material-theme-lighter');
    expect(light).toMatch(/<span style="color:#[0-9A-Fa-f]+">const<\/span>/);
    expect(cachedHighlight('light', 'ts', 'const a = 137;')).toBe(light);
    const dark = await highlightCode('dark', 'ts', 'const a = 137;');
    expect(dark).toContain('material-theme-palenight');
    expect(dark).not.toBe(light);
  });

  it('returns null, and remembers it, for an unknown language', async () => {
    clearHighlightCache();
    expect(await highlightCode('light', 'no-such-language', 'x')).toBeNull();
    expect(cachedHighlight('light', 'no-such-language', 'x')).toBeNull();
  });
});
