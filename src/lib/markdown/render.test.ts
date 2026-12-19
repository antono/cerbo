import { describe, expect, it } from 'vitest';
import { largePageMarkdown } from '../../../e2e/fixtures/large-page';
import { extractHeadings } from '../outline';
import { toggleTaskListItemAtIndex } from '../task-list';
import { createRenderer } from './render';

const page = createRenderer({ page: true });
const chat = createRenderer({ page: false });

describe('createRenderer on the fixture page', () => {
  const markdown = largePageMarkdown();
  const html = page.render(markdown);
  const sourceHeadings = extractHeadings(markdown);

  it('gives every heading an id equal to the github slug of its text', () => {
    const ids = Array.from(html.matchAll(/<h([1-6]) id="([^"]+)"/g), (m) => ({ level: Number(m[1]), id: m[2] }));
    expect(ids).toHaveLength(sourceHeadings.length);
    expect(ids[0]).toEqual({ level: 1, id: 'large-page' });
    expect(ids[1]).toEqual({ level: 2, id: 'section-1' });
    expect(ids.find((h) => h.id === 'section-137')).toEqual({ level: 2, id: 'section-137' });
    expect(new Set(ids.map((h) => h.id)).size).toBe(ids.length);
  });

  it('numbers the task items from zero, as toggleTaskListItemAtIndex counts', () => {
    const values = Array.from(html.matchAll(/<input[^>]*type="checkbox"[^>]*>/g), ([tag]) => /value="(\d+)"/.exec(tag)![1]);
    const sourceTasks = markdown.split('\n').filter((l) => /^\s*[-*+]\s+\[[ xX]\]\s/.test(l)).length;
    expect(values).toHaveLength(sourceTasks);
    expect(values).toEqual(values.map((_, i) => String(i)));
    // Index 1 is the first "done" task; the toggle changes exactly that line.
    const toggled = toggleTaskListItemAtIndex(markdown, 1, false)!;
    expect(toggled.split('\n').filter((l) => l.startsWith('- [ ] done task 1'))).toHaveLength(1);
    expect(html).toContain('data-task-index="1" checked');
  });

  it('renders fences as pre[data-lang] with escaped code', () => {
    const blocks = html.match(/<pre data-lang="ts"><code class="language-ts">/g) ?? [];
    expect(blocks.length).toBeGreaterThan(100);
    expect(html).toContain('<pre data-lang="ts"><code class="language-ts">const answer1 = 1 * 137;\nconsole.log(answer1);\n</code></pre>');
  });

  it('keeps tables, quotes, links and lists', () => {
    expect((html.match(/<table>/g) ?? []).length).toBeGreaterThan(100);
    expect(html).toContain('<blockquote>');
    expect(html).toContain('<a href="https://example.com/1">link</a>');
    expect(html).toContain('<a href="cerbo:///ba079793-b2ff-4ca6-ba88-8764ce6668c3">index</a>');
    expect(html).toContain('<p>item 1.1</p>');
  });
});

describe('createRenderer fences', () => {
  it('turns a mermaid fence into the diagram div holding its escaped source', () => {
    expect(page.render('```mermaid\ngraph TD; A-->B\n```')).toBe('<div class="mermaid-diagram">graph TD; A--&gt;B\n</div>\n');
    expect(page.render('```Mermaid\nx\n```')).toContain('class="mermaid-diagram"');
  });

  it('escapes code and the language, and drops the info after the first word', () => {
    expect(page.render('```js {1}\n<b>&</b>\n```')).toBe('<pre data-lang="js"><code class="language-js">&lt;b&gt;&amp;&lt;/b&gt;\n</code></pre>\n');
    expect(page.render('```"><x\ncode\n```')).not.toContain('"><x');
  });

  it('leaves a fence without a language as a plain pre', () => {
    expect(page.render('```\na\n```')).toBe('<pre><code>a\n</code></pre>\n');
  });
});

describe('createRenderer features', () => {
  it('renders emoji shortcodes but not emoticons', () => {
    expect(page.render(':rocket: :)')).toBe('<p>🚀 :)</p>\n');
  });

  it('makes heading ids unique per render, restarting for each render', () => {
    const md = '# Same\n\n## Same\n';
    expect(page.render(md)).toBe('<h1 id="same">Same</h1>\n<h2 id="same-1">Same</h2>\n');
    expect(page.render(md)).toBe('<h1 id="same">Same</h1>\n<h2 id="same-1">Same</h2>\n');
  });

  it('numbers nested task items in document order and marks the list', () => {
    const html = page.render('- [ ] one\n  - [x] nested\n- [ ] two');
    expect(Array.from(html.matchAll(/value="(\d+)"/g), (m) => m[1])).toEqual(['0', '1', '2']);
    expect(html).toContain('<ul class="contains-task-list">');
    expect(html).toContain('<li class="task-list-item" data-task-list-item="true" data-task-list-index="0">');
    expect(html).not.toMatch(/disabled/);
  });

  it('does not take a bracket pair inside a sentence for a task', () => {
    expect(page.render('- a [ ] b')).not.toContain('checkbox');
  });

  it('renders GFM tables, strikethrough and autolinks', () => {
    const html = page.render('| a | b |\n| - | - |\n| 1 | 2 |\n\n~~gone~~ https://example.com');
    expect(html).toContain('<table>');
    expect(html).toContain('<s>gone</s>');
    expect(html).toContain('<a href="https://example.com">https://example.com</a>');
  });

  it('escapes raw html', () => {
    expect(page.render('<script>x</script>')).not.toContain('<script>');
  });
});

describe('createRenderer({ page: false })', () => {
  it('has no heading ids and shows tasks without letting them toggle', () => {
    const html = chat.render('# Title\n\n- [x] done');
    expect(html).toContain('<h1>Title</h1>');
    expect(html).toContain('<input type="checkbox" class="task-list-checkbox" disabled checked>');
    expect(html).not.toContain('data-task-index');
  });

  it('renders fences the same way', () => {
    expect(chat.render('```ts\nx\n```')).toBe(page.render('```ts\nx\n```'));
  });
});

describe('renderChunks', () => {
  it('joins to the same HTML as render, in several pieces', () => {
    const markdown = largePageMarkdown();
    const chunks = page.renderChunks(markdown, 12_000);
    expect(chunks.length).toBeGreaterThan(5);
    expect(chunks.join('')).toBe(page.render(markdown));
  });
});
