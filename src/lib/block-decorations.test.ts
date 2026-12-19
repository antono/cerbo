import { ensureSyntaxTree } from '@codemirror/language';
import { EditorSelection, type EditorState } from '@codemirror/state';
import { Decoration, EditorView } from '@codemirror/view';
import { describe, expect, it } from 'vitest';
import { makeState } from './markdown-editor-state.js';

const base = 'intro\n\n| Name | Age |\n| --- | --- |\n| Ada 137 | 36 |\n\nmiddle\n\n| A | B |\n| - | - |\n| 1 | 2 |\n\nend 137\n';

/** The block decorations of the state as `from-to` strings. */
function blocks(state: EditorState): string[] {
  const out: string[] = [];
  for (const source of state.facet(EditorView.decorations)) {
    if (typeof source === 'function') continue;
    for (const c = source.iter(); c.value; c.next()) if (c.value.spec.block) out.push(`${c.from}-${c.to}`);
  }
  return out.sort();
}

function fresh(state: EditorState) {
  const s = makeState(state.doc.toString(), { theme: 'light' }).update({ selection: state.selection }).state;
  ensureSyntaxTree(s, s.doc.length, 5000);
  return s;
}

describe('incremental block decorations', () => {
  it('match a full recompute after edits and selection moves', () => {
    let state = makeState(base, { theme: 'light' });
    ensureSyntaxTree(state, state.doc.length, 5000);
    expect(blocks(fresh(state))).toHaveLength(2);
    const steps = [
      { selection: EditorSelection.single(0) },
      { selection: EditorSelection.single(base.indexOf('Ada')) },
      { changes: { from: base.indexOf('middle'), insert: 'x' }, selection: EditorSelection.single(base.indexOf('middle')) },
      { changes: { from: 0, insert: '```\n' } },
      { changes: { from: 0, to: 4 } },
      { changes: { from: base.indexOf('| 1 | 2 |'), to: base.indexOf('| 1 | 2 |') + 3 } },
    ];
    for (const spec of steps) {
      state = state.update(spec).state;
      ensureSyntaxTree(state, state.doc.length, 5000);
      state = state.update({}).state;
      expect(blocks(state)).toEqual(blocks(fresh(state)));
    }
  });
});
