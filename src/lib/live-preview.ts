/**
 * Live preview of the Write mode (design D2): away from the caret the markdown
 * syntax marks are hidden and the text is styled as it reads. The document is
 * never changed; only what is drawn.
 *
 * Reveal rule: an inline element (emphasis, strike, inline code, link) shows
 * its marks while a selection touches it (the boundaries count). A block
 * element (heading, quote, code fence block, list item mark) shows them while
 * a selection touches the block. Only `view.visibleRanges` are walked.
 */
import { syntaxTree } from '@codemirror/language';
import { type EditorState, type Extension, type Range } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate, WidgetType } from '@codemirror/view';
import type { SyntaxNode } from '@lezer/common';

class BulletWidget extends WidgetType {
  eq() {
    return true;
  }
  toDOM() {
    const el = document.createElement('span');
    el.className = 'cm-lp-bullet';
    el.textContent = '•';
    return el;
  }
  // The editor handles clicks on it, so a click puts the caret next to it.
  ignoreEvent() {
    return false;
  }
}

/** The `[ ]` / `[x]` box of a task item; a click flips the mark in place. */
class TaskWidget extends WidgetType {
  constructor(readonly checked: boolean) {
    super();
  }
  eq(other: TaskWidget) {
    return other.checked === this.checked;
  }
  toDOM(view: EditorView) {
    const box = document.createElement('input');
    box.type = 'checkbox';
    box.className = 'cm-lp-task';
    box.checked = this.checked;
    box.setAttribute('data-testid', 'task-box');
    // A mousedown must not move the caret or focus the box.
    box.addEventListener('mousedown', (e) => e.preventDefault());
    box.addEventListener('click', (e) => {
      e.preventDefault();
      toggleTask(view, view.posAtDOM(box));
    });
    return box;
  }
  ignoreEvent(event: Event) {
    return event.type === 'mousedown' || event.type === 'click';
  }
}

/**
 * Flips the task mark of the `[ ]` / `[x]` that starts at `pos`: one character
 * changes, so the caret stays where it is. Returns whether a mark was there.
 */
export function toggleTask(view: EditorView, pos: number): boolean {
  const text = view.state.sliceDoc(pos, pos + 3);
  const m = /^\[([ xX])\]$/.exec(text);
  if (!m) return false;
  view.dispatch({ changes: { from: pos + 1, to: pos + 2, insert: m[1] === ' ' ? 'x' : ' ' }, userEvent: 'input.task' });
  return true;
}

const hide = Decoration.replace({});
const taskBox = (checked: boolean) => Decoration.replace({ widget: new TaskWidget(checked) });
const bullet = Decoration.replace({ widget: new BulletWidget() });

const INLINE_MARKS: Record<string, readonly string[]> = {
  Emphasis: ['EmphasisMark'],
  StrongEmphasis: ['EmphasisMark'],
  Strikethrough: ['StrikethroughMark'],
  InlineCode: ['CodeMark'],
  Link: ['LinkMark', 'URL', 'LinkTitle'],
  WikiLink: ['WikiLinkMark'],
  Mention: ['MentionMark'],
};

interface Span {
  from: number;
  to: number;
}

function touches(selection: readonly Span[], from: number, to: number) {
  return selection.some((r) => r.from <= to && r.to >= from);
}

function children(node: SyntaxNode, names: readonly string[]): SyntaxNode[] {
  const out: SyntaxNode[] = [];
  for (let c = node.firstChild; c; c = c.nextSibling) if (names.includes(c.name)) out.push(c);
  return out;
}

/** The decorations for the given document ranges with the given selection. */
export function computeLivePreview(state: EditorState, ranges: readonly Span[], selection: readonly Span[] = state.selection.ranges): DecorationSet {
  const doc = state.doc;
  const out: Range<Decoration>[] = [];
  const lineDecorated = new Set<string>();
  const seen = new Set<number>();

  const line = (pos: number, cls: string, attr?: string) => {
    const l = doc.lineAt(pos);
    const key = `${l.from}:${cls}`;
    if (lineDecorated.has(key)) return;
    lineDecorated.add(key);
    out.push(Decoration.line({ class: cls, attributes: attr ? { 'data-lp': attr } : undefined }).range(l.from));
  };
  const lines = (from: number, to: number, cls: string, attr?: string) => {
    for (let n = doc.lineAt(from).number; n <= doc.lineAt(to).number; n++) line(doc.line(n).from, cls, attr);
  };
  /** Hides `from..to`, and one space after it when `space`. */
  const replace = (from: number, to: number, deco: Decoration = hide, space = false) => {
    if (space && doc.sliceString(to, to + 1) === ' ') to++;
    if (from < to) out.push(deco.range(from, to));
  };

  for (const range of ranges) {
    syntaxTree(state).iterate({
      from: range.from,
      to: range.to,
      enter: (ref) => {
        const name = ref.name;
        const id = ref.from * 4096 + ref.type.id;
        if (seen.has(id)) return;
        seen.add(id);
        const node = ref.node;

        const heading = /^ATXHeading([1-6])$/.exec(name);
        if (heading) {
          if (touches(selection, ref.from, ref.to)) return;
          line(ref.from, `cm-lp-h${heading[1]}`, `h${heading[1]}`);
          for (const mark of children(node, ['HeaderMark'])) replace(mark.from, mark.to, hide, true);
          return;
        }
        if (name === 'Blockquote') {
          if (touches(selection, ref.from, ref.to)) return;
          lines(ref.from, ref.to, 'cm-lp-quote', 'quote');
          // Nested quotes have their own QuoteMarks below this node; they are
          // hidden by this block's reveal state too.
          syntaxTree(state).iterate({
            from: ref.from,
            to: ref.to,
            enter: (n) => {
              if (n.name === 'QuoteMark') replace(n.from, n.to, hide, true);
            },
          });
          return;
        }
        if (name === 'ListItem') {
          const mark = children(node, ['ListMark'])[0];
          if (!mark) return;
          const l = doc.lineAt(mark.from);
          if (touches(selection, l.from, l.to)) return;
          const marker = node.getChild('Task')?.getChild('TaskMarker');
          if (marker) {
            // A task item: the box stands in for the bullet and the `[ ]`.
            replace(mark.from, mark.to, hide, true);
            replace(marker.from, marker.to, taskBox(/[xX]/.test(doc.sliceString(marker.from + 1, marker.from + 2))));
            return;
          }
          if (node.parent?.name === 'BulletList') replace(mark.from, mark.to, bullet);
          return;
        }
        if (name === 'FencedCode') {
          if (touches(selection, ref.from, ref.to)) return;
          const marks = children(node, ['CodeMark']);
          const open = marks[0];
          const close = marks.length > 1 ? marks[marks.length - 1] : undefined;
          const first = doc.lineAt(ref.from).number;
          const last = doc.lineAt(ref.to).number;
          for (let n = first; n <= last; n++) {
            const l = doc.line(n);
            const fence = (open && n === doc.lineAt(open.from).number) || (close && n === doc.lineAt(close.from).number);
            line(l.from, fence ? 'cm-lp-fence' : 'cm-lp-code', fence ? 'fence' : 'code');
          }
          for (const part of children(node, ['CodeMark', 'CodeInfo'])) replace(part.from, part.to);
          return;
        }
        const marks = INLINE_MARKS[name];
        if (marks) {
          if (touches(selection, ref.from, ref.to)) return;
          // `[text]` and `[text][ref]` are no link with a target: leave them.
          if (name === 'Link' && !children(node, ['URL']).length) return;
          for (const mark of children(node, marks)) replace(mark.from, mark.to);
        }
      },
    });
  }
  return Decoration.set(out, true);
}

/** The ranges hidden or replaced in `set`; for tests and tooling. */
export function replacedRanges(set: DecorationSet): Span[] {
  const spans: Span[] = [];
  const cursor = set.iter();
  while (cursor.value) {
    if (cursor.to > cursor.from) spans.push({ from: cursor.from, to: cursor.to });
    cursor.next();
  }
  return spans;
}

const plugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = computeLivePreview(view.state, view.visibleRanges);
    }
    update(u: ViewUpdate) {
      // No decoration changes while the keyboard composes text (IME, Android).
      if (u.view.composing) {
        if (u.docChanged) this.decorations = this.decorations.map(u.changes);
        return;
      }
      if (u.docChanged || u.viewportChanged || u.selectionSet || syntaxTree(u.startState) !== syntaxTree(u.state) || u.transactions.length === 0) {
        this.decorations = computeLivePreview(u.state, u.view.visibleRanges);
      }
    }
  },
  { decorations: (v) => v.decorations }
);

const theme = EditorView.baseTheme({
  '.cm-lp-quote': { borderLeft: '3px solid var(--border, #9ca3af)', paddingLeft: '0.8em', color: 'var(--fg-muted, #6b7280)' },
  '.cm-lp-code, .cm-lp-fence': { backgroundColor: 'color-mix(in oklab, var(--fg, #888) 7%, transparent)', fontFamily: 'var(--font-mono, monospace)', paddingLeft: '0.8em' },
  '.cm-lp-fence': { display: 'block', height: '0.6em', lineHeight: '0.6em', overflow: 'hidden' },
  '.cm-lp-task': { margin: '0 0.4em 0 0', verticalAlign: 'middle' },
  '.cm-lp-bullet': { display: 'inline-block', width: '1em', textAlign: 'center' },
});

export function livePreview(): Extension {
  return [plugin, theme];
}
