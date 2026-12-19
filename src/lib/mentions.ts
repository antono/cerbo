/**
 * Mentions in the Write mode (design D3): the text of a `[Text]{prefix:Type}`
 * is styled like the preview's mention (`.mention`, `.mention.unresolved` for
 * a prefix the vault does not know). The marks are hidden by the live preview
 * (`live-preview.ts`) away from the caret.
 *
 * The prefix map is read when the decorations are built; announce a changed
 * map with `linksChanged` (`cerbo-links.ts`).
 */
import { syntaxTree } from '@codemirror/language';
import { type EditorState, type Extension, type Range } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate } from '@codemirror/view';
import { linksChanged } from './cerbo-links.js';
import { type PrefixMap, resolveMentionType } from './mention-plugin.js';

interface Span {
  from: number;
  to: number;
}

const TAIL = /^\{([A-Za-z_][\w.-]*):([^\s{}[\]]+)\}$/;

/** The mention decorations for the given document ranges. */
export function computeMentions(state: EditorState, ranges: readonly Span[], getPrefixes: () => PrefixMap | null): DecorationSet {
  const out: Range<Decoration>[] = [];
  const doc = state.doc;
  const prefixes = getPrefixes();
  for (const range of ranges) {
    syntaxTree(state).iterate({
      from: range.from,
      to: range.to,
      enter: (ref) => {
        if (ref.name !== 'Mention') return;
        const marks: { from: number; to: number }[] = [];
        for (let c = ref.node.firstChild; c; c = c.nextSibling) if (c.name === 'MentionMark') marks.push(c);
        if (marks.length < 2) return;
        const textFrom = marks[0].to;
        const textTo = marks[1].from;
        const tail = TAIL.exec(doc.sliceString(textTo + 1, ref.to));
        if (!tail || textFrom >= textTo) return;
        const type = resolveMentionType(prefixes, tail[1], tail[2]);
        const title = type.status === 'resolved' ? `${type.written}\n${type.iri}` : type.status === 'unresolved' ? `${type.written}\nUnknown prefix "${type.prefix}" in this vault` : type.written;
        out.push(
          Decoration.mark({
            class: type.status === 'unresolved' ? 'cm-lp-mention mention unresolved' : 'cm-lp-mention mention',
            attributes: { 'data-mention-type': type.written, title, ...(type.status === 'resolved' ? { 'data-mention-iri': type.iri } : {}) },
          }).range(textFrom, textTo)
        );
      },
    });
  }
  return Decoration.set(out, true);
}

function plugin(getPrefixes: () => PrefixMap | null) {
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = computeMentions(view.state, view.visibleRanges, getPrefixes);
      }
      update(u: ViewUpdate) {
        if (u.view.composing) {
          if (u.docChanged) this.decorations = this.decorations.map(u.changes);
          return;
        }
        const announced = u.transactions.some((tr) => tr.effects.some((e) => e.is(linksChanged)));
        if (announced || u.docChanged || u.viewportChanged || syntaxTree(u.startState) !== syntaxTree(u.state)) {
          this.decorations = computeMentions(u.state, u.view.visibleRanges, getPrefixes);
        }
      }
    },
    { decorations: (v) => v.decorations }
  );
}

const theme = EditorView.baseTheme({
  '.cm-lp-mention': { color: 'var(--primary, #1a56db)', borderBottom: '1px dotted currentColor' },
  '.cm-lp-mention.unresolved': { color: '#b45309', borderBottomStyle: 'dashed' },
});

/** Styling of the mentions of a page; `getPrefixes` is null until the vault's prefix map loads. */
export function mentions(getPrefixes: () => PrefixMap | null): Extension {
  return [plugin(getPrefixes), theme];
}
