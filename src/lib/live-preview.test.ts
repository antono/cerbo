import { ensureSyntaxTree } from '@codemirror/language';
import { describe, expect, it } from 'vitest';
import { computeLivePreview, replacedRanges, toggleTask } from './live-preview.js';
import { makeState } from './markdown-editor-state.js';

/** The hidden text pieces for a caret (or selection) in `doc`. */
function hidden(doc: string, from: number, to = from) {
  const state = makeState(doc, { theme: 'light' });
  ensureSyntaxTree(state, doc.length, 5000);
  const set = computeLivePreview(state, [{ from: 0, to: doc.length }], [{ from, to }]);
  return replacedRanges(set).map((r) => doc.slice(r.from, r.to));
}

describe('live preview: which ranges are hidden', () => {
  const heading = '## Section 137\n\nbody\n';
  it('hides the heading hashes and their space away from the caret', () => {
    expect(hidden(heading, heading.length - 2)).toEqual(['## ']);
  });
  it('reveals them with the caret on the heading line, at both ends', () => {
    expect(hidden(heading, 0)).toEqual([]);
    expect(hidden(heading, 5)).toEqual([]);
    expect(hidden(heading, '## Section 137'.length)).toEqual([]);
  });

  const emph = 'a **bold** and *it* and ~~gone~~ and `code` end';
  it('hides inline marks away from the caret', () => {
    expect(hidden(emph, emph.length)).toEqual(['**', '**', '*', '*', '~~', '~~', '`', '`']);
  });
  it('reveals only the inline element the caret touches', () => {
    const at = emph.indexOf('bold') + 1;
    expect(hidden(emph, at)).toEqual(['*', '*', '~~', '~~', '`', '`']);
    // The boundary counts as touching.
    expect(hidden(emph, emph.indexOf('**bold**'))).not.toContain('**');
    expect(hidden(emph, emph.indexOf('**bold**') + '**bold**'.length)).not.toContain('**');
  });
  it('reveals a link for a selection that spans it and the next paragraph', () => {
    const doc = 'see [site](https://x.test) here\n\nnext para\n';
    expect(hidden(doc, doc.length)).toEqual(['[', ']', '(', 'https://x.test', ')']);
    expect(hidden(doc, 0, doc.length)).toEqual([]);
    expect(hidden(doc, doc.indexOf('ite'), doc.length)).toEqual([]);
  });
  it('hides link brackets and the URL, and shows them with the caret inside', () => {
    const doc = 'see [site](https://x.test) here\n';
    expect(hidden(doc, doc.length)).toEqual(['[', ']', '(', 'https://x.test', ')']);
    expect(hidden(doc, doc.indexOf('ite'))).toEqual([]);
  });
  it('leaves a bracket pair without a target alone', () => {
    const doc = 'see [x] and [y][z] here\n';
    expect(hidden(doc, doc.length)).toEqual([]);
  });
  it('hides wikilink brackets and shows them with the caret on the link', () => {
    const doc = 'see [[Title]] here\n';
    expect(hidden(doc, doc.length)).toEqual(['[[', ']]']);
    expect(hidden(doc, doc.indexOf('itle'))).toEqual([]);
  });

  it('hides quote marks by block', () => {
    const doc = '> one\n> two\n\nafter\n';
    expect(hidden(doc, doc.length)).toEqual(['> ', '> ']);
    expect(hidden(doc, 7)).toEqual([]);
  });

  it('shows list bullets as a widget and reveals the mark on its line', () => {
    const doc = '- a\n- b\n\n1. c\n';
    expect(hidden(doc, doc.length)).toEqual(['-', '-']);
    expect(hidden(doc, 1)).toEqual(['-']);
  });

  it('hides code fences away from the block and reveals the block as one', () => {
    const doc = 'x\n\n```ts\nconst a = 1;\n```\n\ny\n';
    expect(hidden(doc, 0)).toEqual(['```', 'ts', '```']);
    expect(hidden(doc, doc.indexOf('const') + 2)).toEqual([]);
    expect(hidden(doc, doc.indexOf('```ts'))).toEqual([]);
  });

  it('replaces a task marker by a box and reveals the line with the caret on it', () => {
    const doc = '- [ ] open 137\n- [x] done 137\n\nend\n';
    expect(hidden(doc, doc.length)).toEqual(['- ', '[ ]', '- ', '[x]']);
    expect(hidden(doc, 3)).toEqual(['- ', '[x]']);
  });
});

describe('toggleTask', () => {
  const run = (doc: string, pos: number) => {
    let state = makeState(doc, { theme: 'light' });
    const view = { state, dispatch: (spec: any) => (state = state.update(spec).state) } as any;
    state = state.update({ selection: { anchor: doc.length } }).state;
    const ok = toggleTask(view, pos);
    return { ok, text: state.doc.toString(), head: state.selection.main.head };
  };
  it('flips one character and keeps the caret', () => {
    expect(run('- [ ] a\n', 2)).toEqual({ ok: true, text: '- [x] a\n', head: 8 });
    expect(run('- [X] a\n', 2).text).toBe('- [ ] a\n');
  });
  it('does nothing where no mark starts', () => {
    expect(run('- [ ] a\n', 0).ok).toBe(false);
  });
});
