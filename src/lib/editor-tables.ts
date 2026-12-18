/**
 * Table block widgets of the Write mode (design D3): with the caret outside a
 * GFM table the table is drawn as a grid by the D5 renderer, without its pipes
 * and delimiter row. With a selection touching the table its markdown is shown.
 *
 * Block decorations may not come from a ViewPlugin, so this is a StateField.
 */
import { syntaxTree } from '@codemirror/language';
import { type EditorState, type Extension, type Range } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, WidgetType } from '@codemirror/view';
import { blockDecorations } from './block-decorations.js';
import { createRenderer } from './markdown/render';

const renderer = createRenderer({ page: false });

class TableWidget extends WidgetType {
  constructor(readonly source: string) {
    super();
  }
  eq(other: TableWidget) {
    return other.source === this.source;
  }
  toDOM(view: EditorView) {
    const wrap = document.createElement('div');
    wrap.className = 'cm-lp-table';
    wrap.setAttribute('data-testid', 'editor-table');
    // The renderer escapes text and drops raw HTML; this is a table of the page itself.
    wrap.innerHTML = renderer.render(this.source);
    // A click puts the caret at the start of the table, which shows its markdown.
    wrap.addEventListener('mousedown', (e) => {
      e.preventDefault();
      view.dispatch({ selection: { anchor: view.posAtDOM(wrap) }, scrollIntoView: true });
      view.focus();
    });
    return wrap;
  }
  ignoreEvent() {
    return true;
  }
}

/** The table decorations between two positions with the state's selection. */
function tableRanges(state: EditorState, from: number, to: number): Range<Decoration>[] {
  const out: Range<Decoration>[] = [];
  const selection = state.selection.ranges;
  syntaxTree(state).iterate({
    from,
    to,
    enter: (ref) => {
      if (ref.name !== 'Table') return;
      if (selection.some((r) => r.from <= ref.to && r.to >= ref.from)) return false;
      const from = state.doc.lineAt(ref.from).from;
      const to = state.doc.lineAt(ref.to).to;
      out.push(Decoration.replace({ widget: new TableWidget(state.sliceDoc(from, to)), block: true }).range(from, to));
      return false;
    },
  });
  return out;
}

/** The table decorations for the whole document with the given selection. */
export function computeTables(state: EditorState): DecorationSet {
  return Decoration.set(tableRanges(state, 0, state.doc.length), true);
}

export function editorTables(): Extension {
  const field = blockDecorations(tableRanges);
  const theme = EditorView.baseTheme({
    '.cm-lp-table': { padding: '0.3em 0', overflowX: 'auto' },
    '.cm-lp-table table': { borderCollapse: 'collapse' },
    '.cm-lp-table th, .cm-lp-table td': { border: '1px solid var(--border, #9ca3af)', padding: '0.25em 0.6em', textAlign: 'left' },
    '.cm-lp-table th': { fontWeight: '600' },
  });
  return [field, theme];
}
