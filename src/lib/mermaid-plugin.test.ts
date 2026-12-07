import { describe, expect, it } from 'vitest';
import { unified } from 'unified';
import remarkParse from 'remark-parse';
import remarkRehype from 'remark-rehype';
import rehypeStringify from 'rehype-stringify';
import type { Root } from 'mdast';
import { markMermaidBlocks } from './mermaid-plugin';

function render(md: string): string {
  return String(
    unified()
      .use(remarkParse)
      .use(() => (tree: Root) => markMermaidBlocks(tree))
      .use(remarkRehype)
      .use(rehypeStringify)
      .processSync(md),
  );
}

describe('markMermaidBlocks', () => {
  it('turns a mermaid fence into a diagram block holding its source', () => {
    const html = render('```mermaid\ngraph LR\n  A --> B\n```\n');
    expect(html).toBe('<div class="mermaid-diagram">graph LR\n  A --> B</div>');
  });

  it('leaves other code blocks alone', () => {
    expect(render('```js\nlet a = 137;\n```\n')).toContain('<pre><code class="language-js">');
  });
});
