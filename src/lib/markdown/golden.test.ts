/**
 * Golden test of the markdown-it renderer (editor-replacement change,
 * tasks 2.4 and 6.1). While the old renderer was still in the tree, its output
 * was compared with this one on the fixture page, every `test-vault.cerbo` page and a
 * page that uses each GFM feature, and they matched (apart from the footnotes
 * below). With it gone, the element structure of the feature page is kept as a
 * snapshot, and the fixture page and every vault page must still render.
 *
 * The HTML is cut into tags and text, whitespace collapsed and the attributes
 * sorted. Plain markdown only: the Cerbo rules have their own tests.
 */
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { largePageMarkdown } from '../../../e2e/fixtures/large-page';
import { createRenderer } from './render';

const renderer = createRenderer({ page: true });

/** A token of HTML: `<tag a="1">`, `</tag>` or a run of text. */
const TOKEN = /<(\/?)([a-zA-Z][a-zA-Z0-9-]*)((?:\s+[^\s=>/]+(?:=(?:"[^"]*"|'[^']*'|[^\s>]+))?)*)\s*(\/?)>|[^<]+/g;
const ATTRIBUTE = /([^\s=>/]+)(?:=(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/g;

/**
 * Normalisation, so the snapshot holds structure and not byte layout: text
 * entities are decoded, `<s>` and `<del>` are the same, a table cell's
 * `style="text-align:x"` is written `align`, `pre` loses `data-lang` (read by
 * the lazy highlighter, D6), a task checkbox keeps only `type` and `checked`,
 * `li` and `ul` lose the `data-task-list-*` markers, and the aria-hidden
 * heading anchor (if any) is dropped.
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

const structure = (markdown: string) => normalise(renderer.render(markdown));

function vaultPages(dir = 'test-vault.cerbo'): string[] {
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

describe('markdown-it renderer, plain markdown', () => {
  it('keeps the element structure of the feature page', () => {
    expect(structure(FEATURES).join('\n')).toMatchSnapshot();
  });

  it('renders the fixture page', () => {
    expect(structure(largePageMarkdown()).length).toBeGreaterThan(1000);
  });

  for (const path of vaultPages()) {
    it(`renders ${path}`, () => {
      const markdown = readFileSync(path, 'utf8');
      expect(() => structure(markdown)).not.toThrow();
    });
  }

  it('leaves footnotes as text: no footnote syntax in the renderer (D5), and Cerbo pages do not use them', () => {
    expect(renderer.render('Note[^1]\n\n[^1]: The note.\n')).toContain('Note[^1]');
  });
});
