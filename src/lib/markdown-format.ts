/**
 * Formatting commands of the Write mode (the toolbar buttons and Mod-b / Mod-i).
 * They edit the markdown text, as one undo step each. Pure CodeMirror.
 */
import { EditorSelection } from '@codemirror/state';
import type { Command } from '@codemirror/view';

/** Wrap each selection in `mark`; a selection already wrapped (or holding it) is unwrapped. */
export function toggleWrap(mark: string): Command {
  return (view) => {
    const len = mark.length;
    const spec = view.state.changeByRange((range) => {
      const doc = view.state.doc;
      const before = doc.sliceString(Math.max(0, range.from - len), range.from);
      const after = doc.sliceString(range.to, Math.min(doc.length, range.to + len));
      if (before === mark && after === mark) {
        return {
          changes: [
            { from: range.from - len, to: range.from },
            { from: range.to, to: range.to + len },
          ],
          range: EditorSelection.range(range.from - len, range.to - len),
        };
      }
      return {
        changes: [
          { from: range.from, insert: mark },
          { from: range.to, insert: mark },
        ],
        range: EditorSelection.range(range.from + len, range.to + len),
      };
    });
    view.dispatch(view.state.update(spec, { scrollIntoView: true, userEvent: 'input.format' }));
    return true;
  };
}

/** Toggle `prefix` at the start of every line the selection touches. */
export function toggleLinePrefix(prefix: string): Command {
  return (view) => {
    const { state } = view;
    const lines = new Set<number>();
    for (const r of state.selection.ranges) {
      const first = state.doc.lineAt(r.from).number;
      const last = state.doc.lineAt(r.to).number;
      for (let n = first; n <= last; n++) lines.add(n);
    }
    const all = [...lines].map((n) => state.doc.line(n));
    const everyHas = all.every((l) => l.text.startsWith(prefix));
    const changes = all.map((l) =>
      everyHas ? { from: l.from, to: l.from + prefix.length } : { from: l.from, insert: prefix },
    );
    view.dispatch({ changes, scrollIntoView: true, userEvent: 'input.format' });
    return true;
  };
}

/** `[selection](url)` with the caret in the parentheses. */
export const insertLink: Command = (view) => {
  const spec = view.state.changeByRange((range) => {
    const text = view.state.sliceDoc(range.from, range.to);
    const insert = `[${text}]()`;
    return {
      changes: { from: range.from, to: range.to, insert },
      range: EditorSelection.cursor(range.from + insert.length - 1),
    };
  });
  view.dispatch(view.state.update(spec, { scrollIntoView: true, userEvent: 'input.format' }));
  return true;
};

export const toggleBold = toggleWrap('**');
export const toggleItalic = toggleWrap('*');
export const toggleStrike = toggleWrap('~~');
export const toggleCode = toggleWrap('`');
export const toggleBullet = toggleLinePrefix('- ');
export const toggleQuote = toggleLinePrefix('> ');
