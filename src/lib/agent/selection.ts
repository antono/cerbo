/**
 * The passage a right-click is on (change `add-agent-chat-context`): the
 * selection inside a `[data-quote-source]` container (a note's editor or
 * preview, `page`; the agent feed, `chat`), read when the menu opens because
 * choosing an entry may clear it.
 */

export interface QuoteSource {
  kind: 'page' | 'chat';
  /** The page UUID for `page`; empty for `chat`. */
  path: string;
}

export interface SelectedPassage {
  source: QuoteSource;
  text: string;
}

/** The selected text of a textarea or input; '' when none. */
export function fieldSelection(field: { value: string; selectionStart: number | null; selectionEnd: number | null }): string {
  const { selectionStart: start, selectionEnd: end } = field;
  if (start === null || end === null || end <= start) return '';
  return field.value.slice(start, end);
}

/** The quote source `target` sits in, if any. */
export function quoteSourceOf(target: Element | null): { el: HTMLElement; source: QuoteSource } | null {
  const el = target?.closest<HTMLElement>('[data-quote-source]');
  if (!el) return null;
  const kind = el.dataset.quoteSource;
  if (kind === 'page' && el.dataset.page) return { el, source: { kind, path: el.dataset.page } };
  if (kind === 'chat') return { el, source: { kind, path: '' } };
  return null;
}

/** The non-blank passage selected where `target` was right-clicked, or null. */
export function selectedPassage(target: EventTarget | null, selection: Selection | null): SelectedPassage | null {
  if (!(target instanceof Element)) return null;
  const found = quoteSourceOf(target);
  if (!found) return null;
  let text = '';
  if (target instanceof HTMLTextAreaElement || target instanceof HTMLInputElement) {
    text = fieldSelection(target);
  } else if (selection && !selection.isCollapsed && selection.rangeCount > 0) {
    const range = selection.getRangeAt(0);
    if (found.el.contains(range.commonAncestorContainer)) text = selection.toString();
  }
  return text.trim() ? { source: found.source, text } : null;
}

/** Where a selection bubble points: the middle of the top edge of what is selected. */
export interface PassageAnchor {
  x: number;
  y: number;
}

/**
 * The passage selected right now in a note or the agent chat, and where to
 * point at it, or null. A textarea's selection has no rectangle: the bubble
 * points at `pointer` (where the mouse was released) when it is inside the
 * field, else at the field's top.
 */
export function livePassage(doc: Document, pointer: PassageAnchor | null): (SelectedPassage & { anchor: PassageAnchor }) | null {
  const active = doc.activeElement;
  if (active instanceof HTMLTextAreaElement || active instanceof HTMLInputElement) {
    const found = quoteSourceOf(active);
    const text = found ? fieldSelection(active) : '';
    if (!found || !text.trim()) return null;
    const r = active.getBoundingClientRect();
    const inside = pointer && pointer.x >= r.left && pointer.x <= r.right && pointer.y >= r.top && pointer.y <= r.bottom;
    return { source: found.source, text, anchor: inside ? pointer : { x: r.left + r.width / 2, y: r.top } };
  }
  const selection = doc.getSelection();
  if (!selection || selection.isCollapsed || selection.rangeCount === 0) return null;
  const range = selection.getRangeAt(0);
  const node = range.commonAncestorContainer;
  const found = quoteSourceOf(node instanceof Element ? node : node.parentElement);
  const text = found ? selection.toString() : '';
  if (!found || !text.trim()) return null;
  const r = range.getBoundingClientRect();
  return { source: found.source, text, anchor: { x: r.left + r.width / 2, y: r.top } };
}
