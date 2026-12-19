import { highlightTree } from '@lezer/highlight';
import { ensureSyntaxTree } from '@codemirror/language';
import { describe, expect, it } from 'vitest';
import { highlight, makeState } from './markdown-editor-state.js';

/** Classes by token text for a fenced block, with the given style. */
async function classesOf(dark: boolean) {
  const doc = "```ts\nconst x = 'a'; // c\n```\n";
  const state = makeState(doc, { theme: dark ? 'dark' : 'light' });
  // The nested ts grammar loads lazily: wait until the tree includes it.
  let tree = ensureSyntaxTree(state, doc.length, 5000)!;
  for (let i = 0; i < 50; i++) {
    const out = new Map<string, string>();
    highlightTree(tree, highlight(dark), (from, to, cls) => out.set(doc.slice(from, to), cls));
    if (out.has('const')) return out;
    await new Promise((r) => setTimeout(r, 50));
    tree = ensureSyntaxTree(state, doc.length, 5000)!;
  }
  return new Map<string, string>();
}

describe('code highlighting in Write mode', () => {
  for (const dark of [false, true]) {
    it(`colours keyword, string and comment differently (${dark ? 'dark' : 'light'})`, async () => {
      const out = await classesOf(dark);
      const kw = out.get('const');
      const str = out.get("'a'");
      expect(kw).toBeTruthy();
      expect(str).toBeTruthy();
      expect(kw).not.toBe(str);
      expect(out.get('// c')).toBeTruthy();
      expect(new Set(out.values()).size).toBeGreaterThan(2);
    });
  }
});
