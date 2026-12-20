/**
 * The composer's editable field (design D2 of inline-page-mentions): text
 * nodes, `<br>` line breaks and page pills, read to and written from the
 * message string in which each pill is `[Title](cerbo:///<uuid>)`.
 */

import { detectMention, mentionLink, parseMentions, type Mention, type MentionTrigger } from './composer';

const PILL = 'mention-pill';

/** A pill for `mention`: one unit the caret cannot enter. */
export function pillElement(doc: Document, mention: Mention): HTMLSpanElement {
  const pill = doc.createElement('span');
  pill.className = PILL;
  pill.setAttribute('contenteditable', 'false');
  pill.dataset.uuid = mention.uuid;
  pill.dataset.title = mention.title;
  pill.dataset.testid = 'agent-input-pill';
  pill.textContent = mention.title;
  return pill;
}

export function isPill(node: Node | null): node is HTMLElement {
  return node instanceof Element && node.classList.contains(PILL);
}

const BLOCKS = new Set(['DIV', 'P', 'LI']);

/** The message the field holds: text, `\n` for each line break, a pill as its link. */
export function readField(root: HTMLElement): string {
  let out = '';
  const walk = (node: Node) => {
    for (const child of Array.from(node.childNodes)) {
      if (child.nodeType === Node.TEXT_NODE) {
        out += (child as Text).data.replace(/​/g, '');
      } else if (isPill(child)) {
        out += mentionLink(child.dataset.title ?? child.textContent ?? '', child.dataset.uuid ?? '');
      } else if (child.nodeName === 'BR') {
        out += '\n';
      } else if (child instanceof Element) {
        // A browser may wrap lines in blocks (paste, some keyboards): each starts a line.
        if (BLOCKS.has(child.nodeName) && out && !out.endsWith('\n')) out += '\n';
        walk(child);
      }
    }
  };
  walk(root);
  // The last `<br>` of a field only makes its empty last line visible.
  if (lastLeaf(root)?.nodeName === 'BR') out = out.slice(0, -1);
  return out;
}

function lastLeaf(node: Node): Node | null {
  let last = node.lastChild;
  while (last && last.lastChild && !isPill(last)) last = last.lastChild;
  return last;
}

/** Replace what the field shows with `text`, its links as pills. */
export function writeField(root: HTMLElement, text: string): void {
  const doc = root.ownerDocument;
  root.replaceChildren();
  for (const segment of parseMentions(text)) {
    if ('mention' in segment) {
      root.append(pillElement(doc, segment.mention));
      continue;
    }
    segment.text.split('\n').forEach((line, i) => {
      if (i > 0) root.append(doc.createElement('br'));
      if (line) root.append(doc.createTextNode(line));
    });
  }
  if (text.endsWith('\n')) root.append(doc.createElement('br'));
}

/** Put the caret at the end of the field. */
export function caretToEnd(root: HTMLElement): void {
  const selection = root.ownerDocument.getSelection();
  if (!selection) return;
  const range = root.ownerDocument.createRange();
  range.selectNodeContents(root);
  range.collapse(false);
  selection.removeAllRanges();
  selection.addRange(range);
}

/** The `@mention` the caret is in, with the text node that holds it. */
export interface FieldTrigger extends MentionTrigger {
  node: Text;
  /** The caret's offset in `node`. */
  caret: number;
}

/** The `@query` before the caret, when the caret sits in a text node of `root`. */
export function fieldTrigger(root: HTMLElement): FieldTrigger | null {
  const selection = root.ownerDocument.getSelection();
  if (!selection || selection.rangeCount === 0 || !selection.isCollapsed) return null;
  const node = selection.anchorNode;
  if (!(node instanceof Text) || !root.contains(node)) return null;
  const found = detectMention(node.data, selection.anchorOffset);
  return found ? { ...found, node, caret: selection.anchorOffset } : null;
}

/** Replace the `@query` of `trigger` with a pill and a space; the caret goes after the space. */
export function insertPill(trigger: FieldTrigger, mention: Mention): void {
  const { node, start, caret } = trigger;
  const doc = node.ownerDocument;
  const after = node.splitText(caret);
  node.data = node.data.slice(0, start);
  const pill = pillElement(doc, mention);
  // A space that is already there is kept as the separator.
  const space = after.data.startsWith(' ') ? after : doc.createTextNode(' ');
  node.after(pill);
  if (space !== after) pill.after(space);
  if (!node.data) node.remove();
  if (!after.data) after.remove();
  const selection = doc.getSelection();
  if (!selection) return;
  const range = doc.createRange();
  range.setStart(space, 1);
  range.collapse(true);
  selection.removeAllRanges();
  selection.addRange(range);
}

/**
 * The pill right before a collapsed caret, which Backspace removes whole;
 * null when the caret does not follow one.
 */
export function pillBeforeCaret(root: HTMLElement): HTMLElement | null {
  const selection = root.ownerDocument.getSelection();
  if (!selection || selection.rangeCount === 0 || !selection.isCollapsed) return null;
  const node = selection.anchorNode;
  const offset = selection.anchorOffset;
  if (!node || !root.contains(node)) return null;
  let before: Node | null;
  if (node instanceof Text) {
    if (offset > 0) return null;
    before = node.previousSibling;
  } else {
    before = node.childNodes[offset - 1] ?? null;
  }
  return isPill(before) ? before : null;
}
