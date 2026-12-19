/**
 * Lezer markdown extensions for Cerbo syntax in the Write mode (design D3):
 * `[[Title]]` wikilinks and `[Text]{prefix:Type}` mentions. They mirror the preview's markdown-it rule
 * (`markdown/cerbo-rules.ts`): a non-empty title without `]` or a line break.
 */
import type { InlineContext, MarkdownConfig } from '@lezer/markdown';
import { tags as t } from '@lezer/highlight';

const OPEN = 91; // [

export const WikiLink: MarkdownConfig = {
  defineNodes: [
    { name: 'WikiLink', style: t.link },
    { name: 'WikiLinkMark', style: t.processingInstruction },
  ],
  parseInline: [
    {
      name: 'WikiLink',
      before: 'Link',
      parse(cx: InlineContext, next: number, pos: number) {
        if (next !== OPEN || cx.char(pos + 1) !== OPEN) return -1;
        // A bounded scan: the title ends at the first `]`, which must start `]]`.
        let end = pos + 2;
        for (; end < cx.end; end++) {
          const c = cx.char(end);
          if (c === 93 /* ] */ || c === 10 /* \n */) break;
        }
        if (end === pos + 2 || end + 1 >= cx.end || cx.char(end) !== 93 || cx.char(end + 1) !== 93) return -1;
        return cx.addElement(
          cx.elt('WikiLink', pos, end + 2, [cx.elt('WikiLinkMark', pos, pos + 2), cx.elt('WikiLinkMark', end, end + 2)])
        );
      },
    },
  ],
};

// The same shape as the preview's rule: text without brackets or a line break,
// then `{prefix:Type}` with an identifier-shaped prefix.
const MENTION = /\[([^\[\]\n]+)\]\{([A-Za-z_][\w.-]*):([^\s{}\[\]]+)\}/y;

/**
 * `[Text]{prefix:Type}`: node `Mention` with two `MentionMark` children, the
 * `[` and the `]{prefix:Type}` tail. Runs before `Link`, so the tail is not
 * taken for something else.
 */
export const Mention: MarkdownConfig = {
  defineNodes: [
    { name: 'Mention', style: t.link },
    { name: 'MentionMark', style: t.processingInstruction },
  ],
  parseInline: [
    {
      name: 'Mention',
      before: 'Link',
      parse(cx: InlineContext, next: number, pos: number) {
        if (next !== OPEN) return -1;
        const text = cx.slice(pos, cx.end);
        MENTION.lastIndex = 0;
        const match = MENTION.exec(text);
        if (!match) return -1;
        const end = pos + match[0].length;
        const textEnd = pos + 1 + match[1].length;
        return cx.addElement(cx.elt('Mention', pos, end, [cx.elt('MentionMark', pos, pos + 1), cx.elt('MentionMark', textEnd, end)]));
      },
    },
  ],
};

/** All Cerbo extensions, for `markdown({ extensions })`. */
export const cerboMarkdownExtensions: MarkdownConfig[] = [WikiLink, Mention];
