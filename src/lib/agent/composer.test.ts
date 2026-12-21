import { describe, expect, it } from 'vitest';
import {
  addContext,
  commentedQuote,
  canSend,
  composerKey,
  contextKey,
  detectMention,
  filterMentions,
  mentionLink,
  parseMentions,
  QUOTE_LIMIT,
  quotePreview,
  quoteRef,
} from './composer';

const PAGES = [
  { uuid: 'a', title: 'Vendor onboarding', virtualPath: 'work' },
  { uuid: 'b', title: 'Seven wonders', virtualPath: null },
  { uuid: 'c', title: 'Venn diagrams', virtualPath: 'math' },
  { uuid: 'd', title: 'Meeting notes', virtualPath: null },
];

describe('detectMention', () => {
  it('finds the word after an @ at the start or after a space', () => {
    expect(detectMention('@ven', 4)).toEqual({ start: 0, query: 'ven' });
    expect(detectMention('look at @ven', 12)).toEqual({ start: 8, query: 'ven' });
    expect(detectMention('@', 1)).toEqual({ start: 0, query: '' });
  });

  it('ignores an @ inside a word, such as an email address', () => {
    expect(detectMention('mail me@example', 15)).toBeNull();
  });

  it('only looks before the caret', () => {
    expect(detectMention('@vendor rest', 4)).toEqual({ start: 0, query: 'ven' });
  });

  it('ends at a newline or another @', () => {
    expect(detectMention('@ven\nnext', 9)).toBeNull();
    expect(detectMention('@a @b', 5)).toEqual({ start: 3, query: 'b' });
    expect(detectMention('x', 1)).toBeNull();
  });
});

const UUID = '00000000-0000-4000-8000-000000000137';

describe('mentionLink and parseMentions', () => {
  it('writes a mention as a cerbo link and reads it back between texts', () => {
    const text = `compare ${mentionLink('Vendor onboarding', UUID)} with last year`;
    expect(text).toBe(`compare [Vendor onboarding](cerbo:///${UUID}) with last year`);
    expect(parseMentions(text)).toEqual([
      { text: 'compare ' },
      { mention: { title: 'Vendor onboarding', uuid: UUID } },
      { text: ' with last year' },
    ]);
  });

  it('escapes brackets and backslashes in the title', () => {
    const link = mentionLink('a [b] \\ c', UUID);
    expect(link).toBe(`[a \\[b\\] \\\\ c](cerbo:///${UUID})`);
    expect(parseMentions(link)).toEqual([{ mention: { title: 'a [b] \\ c', uuid: UUID } }]);
  });

  it('keeps other links and plain text as text', () => {
    const text = '[x](https://example.com) and [y](cerbo:///not-a-uuid)';
    expect(parseMentions(text)).toEqual([{ text }]);
    expect(parseMentions('')).toEqual([]);
  });

  it('reads two mentions side by side', () => {
    const two = mentionLink('A', UUID) + mentionLink('B', UUID.toUpperCase());
    expect(parseMentions(two)).toEqual([
      { mention: { title: 'A', uuid: UUID } },
      { mention: { title: 'B', uuid: UUID } },
    ]);
  });
});

describe('filterMentions', () => {
  it('lists pages by prefix first, then by substring', () => {
    expect(filterMentions(PAGES, 'ven').map((c) => c.title)).toEqual([
      'Vendor onboarding',
      'Venn diagrams',
      'Seven wonders',
    ]);
  });

  it('matches the virtual path too', () => {
    expect(filterMentions(PAGES, 'math').map((c) => c.uuid)).toEqual(['c']);
  });

  it('lists some pages for an empty query and respects the limit', () => {
    expect(filterMentions(PAGES, '', [], 2)).toHaveLength(2);
  });

  it('leaves out pages already attached', () => {
    expect(filterMentions(PAGES, 'ven', ['a']).map((c) => c.uuid)).toEqual(['c', 'b']);
  });

  it('finds nothing when nothing matches', () => {
    expect(filterMentions(PAGES, 'zzz')).toEqual([]);
  });
});

describe('context entries', () => {
  const page = { path: 'a', title: 'Vendor onboarding' };
  const quote = { path: 'a', title: 'Vendor onboarding', quote: 'net 137 days' };

  it('adds an object or a passage once', () => {
    let list = addContext([], page);
    list = addContext(list, quote);
    list = addContext(list, { ...page });
    list = addContext(list, { ...quote });
    expect(list).toEqual([page, quote]);
  });

  it('keeps a page and a quote of it apart, and quotes from different sources apart', () => {
    expect(contextKey(page)).not.toBe(contextKey(quote));
    expect(contextKey(quote)).not.toBe(contextKey({ path: '', title: 'Agent chat', quote: 'net 137 days' }));
  });

  it('makes a quote of a selection: trimmed, cut when long, none when blank', () => {
    expect(quoteRef('  net 137 days \n', page)).toEqual(quote);
    expect(quoteRef(' \n ', page)).toBeNull();
    const long = quoteRef('x'.repeat(QUOTE_LIMIT + 137), page);
    expect(long?.quote?.length).toBe(QUOTE_LIMIT + 1);
    expect(long?.quote?.endsWith('…')).toBe(true);
  });

  it('comments on a quote: trimmed, none when blank, and it replaces the same quote in place', () => {
    const commented = commentedQuote(quote, '  too long ');
    expect(commented).toEqual({ ...quote, comment: 'too long' });
    expect(commentedQuote(quote, ' \n')).toBeNull();
    expect(addContext([quote, page], commented!)).toEqual([commented, page]);
  });

  it('previews a quote on one line', () => {
    expect(quotePreview('net\n 137\tdays')).toBe('net 137 days');
    expect(quotePreview('a'.repeat(50), 10)).toBe(`${'a'.repeat(9)}…`);
  });
});

describe('composerKey and canSend', () => {
  it('sends on Enter and breaks the line on Shift+Enter', () => {
    expect(composerKey({ key: 'Enter', shiftKey: false })).toBe('send');
    expect(composerKey({ key: 'Enter', shiftKey: true })).toBe('newline');
    expect(composerKey({ key: 'a', shiftKey: false })).toBe('none');
  });

  it('leaves Enter to the input method while composing', () => {
    expect(composerKey({ key: 'Enter', shiftKey: false, isComposing: true })).toBe('none');
  });

  it('does not send empty text', () => {
    expect(canSend('  \n')).toBe(false);
    expect(canSend('hi')).toBe(true);
  });

  it('sends context alone', () => {
    expect(canSend('', 1)).toBe(true);
    expect(canSend('  ', 0)).toBe(false);
  });
});
