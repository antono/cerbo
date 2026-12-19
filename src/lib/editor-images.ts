/**
 * Image block widgets of the Write mode (design D2): an image whose source is
 * an attachment of the vault, an `assets/` file or an `https` URL is shown as
 * a block. With the caret off its line, an image alone on its line is replaced
 * by the picture; with the caret on the line the markdown stays and the
 * picture is shown below it. The source is resolved by the preview's resolver
 * (`markdown/cerbo-images.ts`); nothing is downloaded here.
 *
 * Block decorations may not come from a ViewPlugin, so this is a StateField.
 */
import { syntaxTree } from '@codemirror/language';
import { type EditorState, type Extension, type Range } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, WidgetType } from '@codemirror/view';
import { blockDecorations } from './block-decorations.js';
import { linksChanged } from './cerbo-links.js';
import { NOT_DOWNLOADED_TITLE, resolveImageSource, type ImageLookups } from './markdown/cerbo-images';

export interface EditorImageContext {
  /** Read when the decorations are built. */
  lookups(): ImageLookups;
  /** An attachment the object list does not know yet. */
  onUnknownObject?(uuid: string): void;
}

type Shown = { kind: 'image'; src: string; alt: string } | { kind: 'not-downloaded'; label: string; alt: string };

class ImageWidget extends WidgetType {
  constructor(readonly shown: Shown) {
    super();
  }
  eq(other: ImageWidget) {
    const a = this.shown;
    const b = other.shown;
    return a.kind === b.kind && a.alt === b.alt && (a.kind === 'image' ? a.src === (b as typeof a).src : a.label === (b as typeof a).label);
  }
  toDOM(view: EditorView) {
    const wrap = document.createElement('div');
    wrap.className = 'cm-lp-image';
    const shown = this.shown;
    if (shown.kind === 'image') {
      const img = document.createElement('img');
      img.src = shown.src;
      img.alt = shown.alt;
      img.loading = 'lazy';
      // The picture changes the height of the block once it is loaded.
      img.addEventListener('load', () => view.requestMeasure());
      img.addEventListener('error', () => view.requestMeasure());
      wrap.append(img);
    } else {
      wrap.classList.add('cerbo-not-downloaded');
      wrap.title = NOT_DOWNLOADED_TITLE;
      wrap.textContent = shown.label;
    }
    return wrap;
  }
  // The editor places the caret for a click on the picture.
  ignoreEvent() {
    return false;
  }
}

/** The image decorations between two positions with the state's selection. */
function imageRanges(state: EditorState, ctx: EditorImageContext, from: number, to: number): Range<Decoration>[] {
  const out: Range<Decoration>[] = [];
  const doc = state.doc;
  const look = ctx.lookups();
  const selection = state.selection.ranges;
  const urlAt = (node: { node: { firstChild: any } }) => {
    for (let c = node.node.firstChild; c; c = c.nextSibling) if (c.name === 'URL') return c;
    return null;
  };
  const replaced = new Set<number>();
  syntaxTree(state).iterate({
    from,
    to,
    enter: (ref) => {
      if (ref.name !== 'Image') return;
      const url = urlAt(ref);
      if (!url) return;
      const src = doc.sliceString(url.from, url.to);
      const alt = doc.sliceString(ref.from, ref.to).match(/^!\[([^\]]*)\]/)?.[1] ?? '';
      const source = /^https:\/\//i.test(src) ? ({ kind: 'image', src } as const) : resolveImageSource(src, alt, look);
      let shown: Shown;
      if (source.kind === 'image') shown = { kind: 'image', src: source.src, alt };
      else if (source.kind === 'not-downloaded') shown = { kind: 'not-downloaded', label: source.label, alt };
      else {
        if (source.kind === 'pending') ctx.onUnknownObject?.(source.uuid);
        return;
      }
      const line = doc.lineAt(ref.from);
      const onLine = selection.some((r) => r.from <= line.to && r.to >= line.from);
      // A picture below a selected range leaves a stray newline when the range is typed over.
      const selected = selection.some((r) => !r.empty && r.from <= line.to && r.to >= line.from);
      const alone = doc.sliceString(line.from, line.to).trim() === doc.sliceString(ref.from, ref.to);
      const widget = new ImageWidget(shown);
      if (!onLine && alone && !replaced.has(line.from)) {
        replaced.add(line.from);
        out.push(Decoration.replace({ widget, block: true }).range(line.from, line.to));
      } else if (!selected) {
        out.push(Decoration.widget({ widget, block: true, side: 1 }).range(line.to));
      }
    },
  });
  return out;
}

/** The image decorations for the whole document with the given selection. */
export function computeImages(state: EditorState, ctx: EditorImageContext): DecorationSet {
  return Decoration.set(imageRanges(state, ctx, 0, state.doc.length), true);
}

export function editorImages(ctx: EditorImageContext): Extension {
  const field = blockDecorations(
    (state, from, to) => imageRanges(state, ctx, from, to),
    (tr) => tr.effects.some((e) => e.is(linksChanged)),
  );
  const theme = EditorView.baseTheme({
    '.cm-lp-image': { padding: '0.3em 0' },
    '.cm-lp-image img': { maxWidth: '100%', maxHeight: '28em', display: 'block' },
    '.cm-lp-image.cerbo-not-downloaded': { color: 'var(--fg-muted, #6b7280)', fontStyle: 'italic' },
  });
  return [field, theme];
}
