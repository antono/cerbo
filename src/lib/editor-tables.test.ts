import { ensureSyntaxTree } from '@codemirror/language';
import { describe, expect, it } from 'vitest';
import { computeTables } from './editor-tables.js';
import { makeState } from './markdown-editor-state.js';

const doc = 'intro\n\n| Name | Age |\n| --- | --- |\n| Ada 137 | 36 |\n\nend\n';
const start = doc.indexOf('| Name');
const end = doc.indexOf('36 |') + 4;

function tables(caret: number) {
  const state = makeState(doc, { theme: 'light' }).update({ selection: { anchor: caret } }).state;
  ensureSyntaxTree(state, doc.length, 5000);
  const set = computeTables(state);
  const out: { from: number; to: number; source: string }[] = [];
  for (const c = set.iter(); c.value; c.next()) out.push({ from: c.from, to: c.to, source: (c.value.spec as { widget: { source: string } }).widget.source });
  return out;
}

describe('editor table widgets', () => {
  it('replaces the table lines with a widget while the caret is outside', () => {
    expect(tables(0)).toEqual([{ from: start, to: end, source: doc.slice(start, end) }]);
    expect(tables(doc.length)).toHaveLength(1);
  });
  it('shows the markdown while the caret is inside or at its edges', () => {
    expect(tables(start)).toEqual([]);
    expect(tables(start + 10)).toEqual([]);
    expect(tables(end)).toEqual([]);
  });
});
