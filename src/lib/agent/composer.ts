/** Composer logic: the `@` mention, the context entries and the keys. */

import { buildLinkIndex, searchLinkIndex, type LinkCandidate } from '../link-picker';
import type { PageRef } from './types';

export interface MentionTrigger {
  /** Index of the `@`. */
  start: number;
  /** The text typed after it, up to the caret. */
  query: string;
}

/**
 * The `@mention` the caret is in: an `@` at the start or after whitespace and
 * the word typed after it. Null when the caret is not in one, or the text
 * after the `@` holds a newline or a second `@`.
 */
export function detectMention(text: string, caret: number): MentionTrigger | null {
  const before = text.slice(0, caret);
  const at = before.lastIndexOf('@');
  if (at < 0) return null;
  if (at > 0 && !/\s/.test(before[at - 1])) return null;
  const query = before.slice(at + 1);
  if (/[\n@]/.test(query)) return null;
  return { start: at, query };
}

/** A page named in the message: the Markdown link `[Title](cerbo:///<uuid>)`. */
export interface Mention {
  title: string;
  uuid: string;
}

export type MessageSegment = { text: string } | { mention: Mention };

/** The link a mention is sent as; `\`, `[` and `]` in the title are escaped. */
export function mentionLink(title: string, uuid: string): string {
  return `[${title.replace(/[\\[\]]/g, '\\$&')}](cerbo:///${uuid})`;
}

const MENTION_LINK = /\[((?:\\.|[^\\\]\n])*)\]\(cerbo:\/\/\/([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12})\)/g;

/** `text` split into plain text and `[Title](cerbo:///<uuid>)` links, in order; empty text is left out. */
export function parseMentions(text: string): MessageSegment[] {
  const out: MessageSegment[] = [];
  let last = 0;
  for (const m of text.matchAll(MENTION_LINK)) {
    if (m.index > last) out.push({ text: text.slice(last, m.index) });
    out.push({ mention: { title: m[1].replace(/\\(.)/g, '$1'), uuid: m[2].toLowerCase() } });
    last = m.index + m[0].length;
  }
  if (last < text.length) out.push({ text: text.slice(last) });
  return out;
}

/** `text` with each page link as its title, for labels and tooltips. */
export function plainText(text: string): string {
  return parseMentions(text)
    .map((s) => ('mention' in s ? s.mention.title : s.text))
    .join('');
}

export interface MentionPage {
  uuid: string;
  title: string;
  virtualPath: string | null;
}

export const MENTION_LIMIT = 8;

/** Pages matching `query` by title or path, prefix matches first, minus the ones in `attached`. */
export function filterMentions(
  pages: readonly MentionPage[],
  query: string,
  attached: readonly string[] = [],
  limit = MENTION_LIMIT,
): LinkCandidate[] {
  const paths = new Map(pages.map((p) => [p.uuid, p.virtualPath]));
  const index = buildLinkIndex(
    pages.map((p) => ({ uuid: p.uuid, title: p.title, objectType: 'page' })),
    (uuid) => paths.get(uuid),
  );
  const skip = new Set(attached);
  return searchLinkIndex(index, query, limit + skip.size)
    .filter((c) => !skip.has(c.uuid))
    .slice(0, limit);
}

/** The longest passage a quote keeps; a longer selection is cut. */
export const QUOTE_LIMIT = 20_000;

/** Two entries are the same context when they name the same object, or quote the same passage of the same source. */
export function contextKey(ref: PageRef): string {
  return ref.quote === undefined ? ref.path : `${ref.path}\u0000${ref.quote}`;
}

/**
 * `list` with `ref` added at the end; an entry with the same key is replaced
 * in place (commenting on a quote already there updates its chip).
 */
export function addContext(list: readonly PageRef[], ref: PageRef): PageRef[] {
  const key = contextKey(ref);
  return list.some((r) => contextKey(r) === key) ? list.map((r) => (contextKey(r) === key ? ref : r)) : [...list, ref];
}

/** `quote` with the person's comment; null when the comment is blank. */
export function commentedQuote(quote: PageRef, comment: string): PageRef | null {
  const text = comment.trim();
  return text ? { ...quote, comment: text } : null;
}

/** A selected passage as a quote entry: trimmed and cut at `QUOTE_LIMIT`; null when blank. */
export function quoteRef(text: string, source: { path: string; title: string }): PageRef | null {
  const quote = text.trim();
  if (!quote) return null;
  const cut = quote.length > QUOTE_LIMIT ? `${quote.slice(0, QUOTE_LIMIT)}…` : quote;
  return { path: source.path, title: source.title, quote: cut };
}

/** The start of a quote on one line, for its chip. */
export function quotePreview(quote: string, max = 40): string {
  const line = quote.replace(/\s+/g, ' ').trim();
  return line.length > max ? `${line.slice(0, max - 1)}…` : line;
}

export type ComposerKey = 'send' | 'newline' | 'none';

/** Enter sends; Shift+Enter is a new line. Enter during IME composition is neither. */
export function composerKey(e: { key: string; shiftKey: boolean; isComposing?: boolean }): ComposerKey {
  if (e.key !== 'Enter' || e.isComposing) return 'none';
  return e.shiftKey ? 'newline' : 'send';
}

/**
 * Whether the message can be sent: some text, or at least one context entry
 * (a comment chip can be the whole message). A busy agent gets it once its
 * turn ends.
 */
export function canSend(text: string, contextCount = 0): boolean {
  return text.trim().length > 0 || contextCount > 0;
}
