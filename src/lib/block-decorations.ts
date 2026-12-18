/**
 * A StateField for block decorations (they may not come from a ViewPlugin)
 * that is cheap while typing on a big page (design D2): a change or a moved
 * selection recomputes only the paragraph around it, the rest is mapped
 * through the change. `compute` walks the syntax tree between two positions.
 */
import { syntaxTree } from '@codemirror/language';
import { type EditorState, type Extension, type Range, StateField, type Transaction } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView } from '@codemirror/view';

export type BlockCompute = (state: EditorState, from: number, to: number) => Range<Decoration>[];

/** A fence can turn everything below it into code, so such an edit recomputes the page. */
const FENCE = /```|~~~/;
/** How far a region grows to the next blank line, so an HTML block or a table stays whole. */
const GROW_LINES = 200;

function grow(state: EditorState, from: number, to: number): [number, number] {
  const doc = state.doc;
  let a = doc.lineAt(Math.min(from, doc.length));
  let b = doc.lineAt(Math.min(to, doc.length));
  for (let i = 0; i < GROW_LINES && a.number > 1; i++) {
    const prev = doc.line(a.number - 1);
    if (prev.text.trim() === '') break;
    a = prev;
  }
  for (let i = 0; i < GROW_LINES && b.number < doc.lines; i++) {
    const next = doc.line(b.number + 1);
    if (next.text.trim() === '') break;
    b = next;
  }
  return [a.from, b.to];
}

export function blockDecorations(compute: BlockCompute, refresh?: (tr: Transaction) => boolean): Extension {
  const whole = (state: EditorState) => Decoration.set(compute(state, 0, state.doc.length), true);
  const field = StateField.define<DecorationSet>({
    create: whole,
    update(deco, tr) {
      if (refresh?.(tr)) return whole(tr.state);
      const before = syntaxTree(tr.startState);
      const after = syntaxTree(tr.state);
      const regions: [number, number][] = [];
      if (tr.docChanged) {
        let fenced = false;
        tr.changes.iterChangedRanges((fromA, toA, fromB, toB) => {
          const a = tr.startState.doc.lineAt(fromA);
          const b = tr.startState.doc.lineAt(toA);
          if (FENCE.test(tr.startState.sliceDoc(a.from, b.to)) || FENCE.test(tr.state.sliceDoc(tr.state.doc.lineAt(fromB).from, tr.state.doc.lineAt(toB).to))) fenced = true;
          regions.push(grow(tr.state, fromB, toB));
        });
        if (fenced) return whole(tr.state);
      }
      if (tr.docChanged || tr.selection) {
        for (const r of tr.startState.selection.ranges) regions.push(grow(tr.state, tr.changes.mapPos(r.from), tr.changes.mapPos(r.to)));
        for (const r of tr.state.selection.ranges) regions.push(grow(tr.state, r.from, r.to));
      }
      // The parser got further without an edit: look at what it added.
      if (after !== before && !tr.docChanged && after.length > before.length) regions.push(grow(tr.state, before.length, after.length));
      if (!regions.length) return deco;

      let mapped = tr.docChanged ? deco.map(tr.changes) : deco;
      const fresh: Range<Decoration>[] = [];
      for (const [from, to] of regions) fresh.push(...compute(tr.state, from, to));
      const spans = regions.concat(fresh.map((r): [number, number] => [r.from, r.to]));
      mapped = mapped.update({ filter: (from, to) => !spans.some(([a, b]) => from <= b && to >= a) });
      // A decoration found twice (two regions reach the same node) is added once.
      const seen = new Set<string>();
      const add = fresh.filter((r) => {
        const key = `${r.from}:${r.to}:${r.value.spec.block ? 1 : 0}:${r.value.spec.side ?? 0}:${r.value.spec.widget?.constructor.name}`;
        if (seen.has(key)) return false;
        seen.add(key);
        return true;
      });
      return mapped.update({ add, sort: true });
    },
    provide: (f) => EditorView.decorations.from(f),
  });
  return field;
}
