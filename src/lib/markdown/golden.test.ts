/**
 * Golden parity (change `replace-carta-editor`, task 2.4): Carta's `renderSSR`
 * (remark + rehype, as the page preview ran it) against the markdown-it
 * renderer, on the fixture page, every `test-vault` page and a page that uses
 * each GFM feature. Only plain markdown is compared: the Cerbo rules have
 * their own tests, and Carta no longer carries them.
 *
 * The HTML of both is cut into tags and text, whitespace collapsed and the
 * attributes sorted, then the two lists are compared. Differences we accept
 * are normalised away in `normalise` or listed in `ACCEPTED`, each with its
 * reason.
 */
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { anchor } from '@cartamd/plugin-anchor';
import { emoji } from '@cartamd/plugin-emoji';
import { Carta } from 'carta-md';
import { largePageMarkdown } from '../../../e2e/fixtures/large-page';
import { createRenderer } from './render';

const carta = new Carta({ sanitizer: false, extensions: [emoji(), anchor()] });
const renderer = createRenderer({ page: true });

/** A token of HTML: `<tag a="1">`, `</tag>` or a run of text. */
const TOKEN = /<(\/?)([a-zA-Z][a-zA-Z0-9-]*)((?:\s+[^\s=>/]+(?:=(?:"[^"]*"|'[^']*'|[^\s>]+))?)*)\s*(\/?)>|[^<]+/g;
const ATTRIBUTE = /([^\s=>/]+)(?:=(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/g;

/**
 * The accepted differences, applied to a token list before comparing:
 *  - `rehype-autolink-headings` (Carta's anchor plugin) wraps the heading
 *    text in a `#id` link with an icon; the preview shows no such link (D5),
 *    so the whole `<a aria-hidden>` element is dropped.
 *  - markdown-it writes `<td style="text-align:x">` where remark writes
 *    `align="x"`: both become `align`.
 *  - remark writes the task checkbox as `<input type="checkbox" disabled>`.
 *    Ours is enabled and carries the task index, class and tabindex the
 *    toggle reads (the Cerbo task rule, which Carta added in its own
 *    `previewTaskListPlugin`, not in `renderSSR`); only `type` and `checked`
 *    are compared, and the `data-task-list-*` markers on `li` are dropped.
 *  - Text entities are decoded (`&#x3C;` and `&lt;` are the same text).
 *  - `~~x~~` is `<del>` in remark and `<s>` in markdown-it: same meaning,
 *    both become `del`.
 *  - `<pre><code>`: Carta's code plugin highlights afterwards, the plain
 *    renderer does not; neither is in `renderSSR` here, so we only strip
 *    markdown-it's `data-lang` on `pre` (read by the lazy highlighter, D6).
 */
function decode(text: string): string {
  return text
    .replace(/&#x([0-9a-f]+);/gi, (_, h) => String.fromCodePoint(parseInt(h, 16)))
    .replace(/&#(\d+);/g, (_, d) => String.fromCodePoint(Number(d)))
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&amp;/g, '&');
}

function normalise(html: string): string[] {
  const out: string[] = [];
  let skipAnchor = 0;
  for (const m of html.matchAll(TOKEN)) {
    const [raw, closing, name, attrText] = m;
    if (!name) {
      const text = decode(raw.replace(/\s+/g, ' ')).trim();
      if (text === '') continue;
      if (skipAnchor === 0) out.push(text);
      continue;
    }
    const tag = name.toLowerCase() === 's' ? 'del' : name.toLowerCase();
    if (closing) {
      if (skipAnchor > 0 && tag === 'a') { skipAnchor--; continue; }
      if (skipAnchor > 0) continue;
      out.push(`</${tag}>`);
      continue;
    }
    const attrs = new Map<string, string>();
    for (const a of (attrText ?? '').matchAll(ATTRIBUTE)) attrs.set(a[1], a[2] ?? a[3] ?? a[4] ?? '');
    if (tag === 'a' && attrs.get('aria-hidden') === 'true') { skipAnchor++; continue; }
    if (skipAnchor > 0) { if (tag === 'span') continue; continue; }
    if (attrs.has('style')) {
      const align = /^text-align:(\w+)$/.exec(attrs.get('style')!);
      if (align && (tag === 'td' || tag === 'th')) { attrs.delete('style'); attrs.set('align', align[1]); }
    }
    if (tag === 'pre') attrs.delete('data-lang');
    if (tag === 'input') for (const k of [...attrs.keys()]) if (k !== 'type' && k !== 'checked') attrs.delete(k);
    if (tag === 'li' || tag === 'ul') for (const k of [...attrs.keys()]) if (k.startsWith('data-task-list')) attrs.delete(k);
    const list = [...attrs].sort(([a], [b]) => a.localeCompare(b)).map(([k, v]) => `${k}="${v}"`);
    out.push(`<${tag}${list.length ? ' ' + list.join(' ') : ''}>`);
  }
  return out;
}

const compare = (markdown: string) => ({
  carta: normalise(carta.renderSSR(markdown)),
  ours: normalise(renderer.render(markdown)),
});

function vaultPages(dir = 'test-vault'): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const path = join(dir, e.name);
    if (e.isDirectory()) return vaultPages(path);
    return e.name.endsWith('.md') && e.name !== 'AGENTS.md' ? [path] : [];
  });
}

/** Every GFM and CommonMark feature the preview used, one block each. */
const FEATURES = `# Heading *one*
## Heading two
## Heading two
### \`code\` heading

Paragraph with **bold**, *italic*, ~~strike~~, \`code\`, a [link](https://example.com "title"), an autolink <https://example.org> and an image ![alt](assets/a.png "t").

Line one  
line two after a hard break.

> quote
> > nested quote

- item
  - nested item
- [ ] open task
- [x] done task
  1. ordered in task

1. one
2. two
3. three

| a | b | c |
|:--|:-:|--:|
| 1 | 2 | 3 |
| \`x\` | **y** | [z](u) |

\`\`\`ts
const a = 1 < 2;
\`\`\`

\`\`\`
no language
\`\`\`

    indented code

---

A bare www.example.com/a_b, a single ~one~ and a README.md or main.rs that stay text.

Raw <b>HTML</b> and a<br>break, dropped as remark did.

<!-- a comment -->

An emoji :tada: and escaped \\*stars\\*.
`;

/**
 * Differences that are accepted rather than normalised away: the markdown,
 * what each renderer does with it, and why we live with it.
 */
const ACCEPTED: { name: string; markdown: string; reason: string; carta: string; ours: string }[] = [
  {
    name: 'footnotes',
    markdown: 'Note[^1]\n\n[^1]: The note.\n',
    reason: 'markdown-it has no footnote syntax in its core and the design (D5) lists no footnote plugin; Cerbo pages do not use them.',
    carta: '<sup>',
    ours: 'Note[^1]',
  },
];

describe('golden parity with Carta renderSSR', () => {
  it('matches on the fixture page', () => {
    const { carta: a, ours: b } = compare(largePageMarkdown());
    expect(b).toEqual(a);
  });

  for (const path of vaultPages()) {
    it(`matches on ${path}`, () => {
      const { carta: a, ours: b } = compare(readFileSync(path, 'utf8'));
      expect(b).toEqual(a);
    });
  }

  it('matches on the feature page', () => {
    const { carta: a, ours: b } = compare(FEATURES);
    expect(b).toEqual(a);
  });

  describe('accepted differences', () => {
    for (const d of ACCEPTED) {
      it(`${d.name}: ${d.reason}`, () => {
        expect(carta.renderSSR(d.markdown)).toContain(d.carta);
        expect(renderer.render(d.markdown)).toContain(d.ours);
        expect(renderer.render(d.markdown)).not.toContain(d.carta);
      });
    }
  });
});
