import { ensureSyntaxTree } from '@codemirror/language';
import { describe, expect, it } from 'vitest';
import { computeLivePreview, replacedRanges } from './live-preview.js';
import { makeState } from './markdown-editor-state.js';
import { computeMentions } from './mentions.js';

const PREFIXES = { schema: 'https://schema.org/' };

function state(doc: string, caret = doc.length) {
  const s = makeState(doc, { theme: 'light' });
  ensureSyntaxTree(s, doc.length, 5000);
  return s.update({ selection: { anchor: caret } }).state;
}

/** Styled pieces as `text:class`. */
function styled(doc: string, prefixes: Record<string, string> | null = PREFIXES) {
  const s = state(doc);
  const out: string[] = [];
  for (const c = computeMentions(s, [{ from: 0, to: doc.length }], () => prefixes).iter(); c.value; c.next()) {
    out.push(`${doc.slice(c.from, c.to)}:${c.value.spec.class}`);
  }
  return out;
}

describe('mentions in the write mode', () => {
  it('styles the text of a mention with a known prefix', () => {
    expect(styled('a [Berlin]{schema:Place} b')).toEqual(['Berlin:cm-lp-mention mention']);
  });
  it('marks an unknown prefix as unresolved, and stays plain before the map loads', () => {
    expect(styled('[X]{nope:Thing}')).toEqual(['X:cm-lp-mention mention unresolved']);
    expect(styled('[X]{nope:Thing}', null)).toEqual(['X:cm-lp-mention mention']);
  });
  it('leaves task boxes, links and malformed mentions alone', () => {
    expect(styled('- [ ] task\n[a](https://x.test)\n[b]{schema}\n[c] {schema:Place}\n[]{schema:Place}')).toEqual([]);
  });
  it('hides the brackets and the type away from the caret, and shows them on touch', () => {
    const doc = 'a [Berlin]{schema:Place} b\n\nlast';
    const away = state(doc, doc.length);
    expect(replacedRanges(computeLivePreview(away, [{ from: 0, to: doc.length }])).map((r) => doc.slice(r.from, r.to))).toEqual(['[', ']{schema:Place}']);
    const on = state(doc, 5);
    expect(replacedRanges(computeLivePreview(on, [{ from: 0, to: doc.length }]))).toEqual([]);
  });
});
