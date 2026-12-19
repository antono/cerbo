/**
 * Cerbo links in the Write mode (design D3): the text of a `[Text](cerbo:///<uuid>)`
 * link and of a `[[Title]]` wikilink is styled resolved or broken from the
 * vault's object list, and Ctrl/Cmd-click opens a resolved target. The marks
 * themselves are hidden by the live preview (`live-preview.ts`).
 *
 * The lookups are read when the decorations are built; a change to the object
 * list is announced with the `linksChanged` effect and redraws them.
 */
import { syntaxTree } from '@codemirror/language';
import { type EditorState, type Extension, type Range, StateEffect } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate } from '@codemirror/view';
import type { SyntaxNode } from '@lezer/common';
import { objectUuidInVault } from './cerbo-uri.js';

export interface CerboLinkContext {
  /** The open vault's id: `cerbo://<id>/<uuid>` names an object of it. */
  vaultId(): string | null | undefined;
  /** Whether the object exists and can be opened. */
  hasObject(uuid: string): boolean;
  /** The uuid of the page with this title, if there is one. */
  pageUuid(title: string): string | undefined;
  /** Opens the object (the owner saves the edited page first). */
  open(uuid: string): void | Promise<void>;
}

/** Dispatch it when the object list or the page titles changed. */
export const linksChanged = StateEffect.define<null>();

interface Span {
  from: number;
  to: number;
}

function marks(node: SyntaxNode, name: string): SyntaxNode[] {
  const out: SyntaxNode[] = [];
  for (let c = node.firstChild; c; c = c.nextSibling) if (c.name === name) out.push(c);
  return out;
}

/** The link decorations for the given document ranges. */
export function computeCerboLinks(state: EditorState, ranges: readonly Span[], ctx: CerboLinkContext): DecorationSet {
  const out: Range<Decoration>[] = [];
  const doc = state.doc;
  const add = (from: number, to: number, resolved: boolean, uuid: string | undefined) => {
    if (from >= to) return;
    out.push(
      Decoration.mark({
        class: `cm-lp-cerbo-link ${resolved ? 'cm-lp-resolved' : 'cm-lp-broken'}`,
        attributes: { 'data-cerbo-resolved': String(resolved), ...(uuid ? { 'data-cerbo-uuid': uuid } : {}) },
      }).range(from, to),
    );
  };
  for (const range of ranges) {
    syntaxTree(state).iterate({
      from: range.from,
      to: range.to,
      enter: (ref) => {
        if (ref.name === 'Link') {
          const node = ref.node;
          const url = marks(node, 'URL')[0];
          const bracket = marks(node, 'LinkMark');
          if (!url || bracket.length < 2) return;
          const uuid = objectUuidInVault(doc.sliceString(url.from, url.to), ctx.vaultId());
          if (!uuid) return;
          add(bracket[0].to, bracket[1].from, ctx.hasObject(uuid), uuid);
        } else if (ref.name === 'WikiLink') {
          const title = doc.sliceString(ref.from + 2, ref.to - 2);
          const uuid = ctx.pageUuid(title);
          add(ref.from + 2, ref.to - 2, uuid !== undefined, uuid);
        }
      },
    });
  }
  return Decoration.set(out, true);
}

function plugin(ctx: CerboLinkContext) {
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = computeCerboLinks(view.state, view.visibleRanges, ctx);
      }
      update(u: ViewUpdate) {
        if (u.view.composing) {
          if (u.docChanged) this.decorations = this.decorations.map(u.changes);
          return;
        }
        const announced = u.transactions.some((tr) => tr.effects.some((e) => e.is(linksChanged)));
        if (announced || u.docChanged || u.viewportChanged || syntaxTree(u.startState) !== syntaxTree(u.state)) {
          this.decorations = computeCerboLinks(u.state, u.view.visibleRanges, ctx);
        }
      }
    },
    { decorations: (v) => v.decorations }
  );
}

const theme = EditorView.baseTheme({
  '.cm-lp-resolved': { color: 'var(--primary, #1a56db)', textDecoration: 'underline' },
  '.cm-lp-broken': { color: '#dc2626', textDecoration: 'underline dashed' },
});

/** Styling and Ctrl/Cmd-click for the Cerbo links of a page. */
export function cerboLinks(ctx: CerboLinkContext): Extension {
  return [
    plugin(ctx),
    theme,
    EditorView.domEventHandlers({
      mousedown(event) {
        if (event.button !== 0 || !(event.ctrlKey || event.metaKey)) return false;
        const el = (event.target as HTMLElement | null)?.closest<HTMLElement>('.cm-lp-cerbo-link');
        const uuid = el?.dataset.cerboUuid;
        if (!el || !uuid || el.dataset.cerboResolved !== 'true') return false;
        event.preventDefault();
        void ctx.open(uuid);
        return true;
      },
    }),
  ];
}
