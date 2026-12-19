/**
 * The markdown renderer of Cerbo (editor-replacement change, design D5):
 * markdown-it with GFM, emoji shortcodes, heading anchors, task lists and the
 * fence output the lazy highlighter and the mermaid observer read. One
 * renderer serves the page preview (`page: true`) and the agent chat
 * (`page: false`).
 *
 * The Cerbo rules (wikilinks, cerbo links, images, mentions) come from
 * `cerbo-rules.ts` when the caller passes a `cerbo` context; the output is
 * plain HTML, to be sanitized by the caller where the text is not the user's own.
 */
import GithubSlugger from 'github-slugger';
import MarkdownIt from 'markdown-it';
import type { StateCore, StateInline, Token } from 'markdown-it';
import anchor from 'markdown-it-anchor';
import { full as emoji } from 'markdown-it-emoji';
import { MERMAID_CLASS } from '../mermaid-plugin';
import { cerboRules, type CerboContext } from './cerbo-rules';

export interface RendererOptions {
  /**
   * A page preview: headings get ids for the outline and task boxes are
   * enabled and numbered for toggling. The agent chat passes false.
   */
  page: boolean;
  /**
   * The vault lookups of the Cerbo syntax: wikilinks, `cerbo:` links and
   * images, `assets/` files and mentions. Without it these stay plain markdown
   * (the agent chat has no page to resolve them against).
   */
  cerbo?: CerboContext;
}

export interface Renderer {
  /** The HTML of `markdown`. Parses it exactly once. */
  render(markdown: string): string;
  /**
   * The same HTML as `render`, cut at top-level block boundaries into pieces
   * of about `chunkChars` characters of source (the last may be smaller), so a
   * big page can be put into the DOM piece by piece. Joined, they equal
   * `render`. Parses it exactly once.
   */
  renderChunks(markdown: string, chunkChars: number): string[];
}

const TASK_MARKER = /^\[([ xX])\]\s+/;

/** Heading ids per render: github-slugger, as rehype-slug did, with `-1`, `-2` for repeats. */
type RenderEnv = { slugger?: GithubSlugger };

/** The markdown-it list container (`ul`/`ol`) that holds the list item at `index`. */
function listOpenOf(tokens: Token[], index: number): Token | null {
  const level = tokens[index].level - 1;
  for (let i = index - 1; i >= 0; i--) {
    if (tokens[i].level === level && (tokens[i].type === 'bullet_list_open' || tokens[i].type === 'ordered_list_open')) return tokens[i];
  }
  return null;
}

/**
 * Turns `- [ ] text` items into task items: the `[ ]` text becomes a
 * `task_checkbox` token. Items are numbered from zero in document order, the
 * way `toggleTaskListItemAtIndex` counts them.
 */
function taskLists(state: StateCore): void {
  const tokens = state.tokens;
  let index = 0;
  for (let i = 2; i < tokens.length; i++) {
    const inline = tokens[i];
    if (inline.type !== 'inline' || tokens[i - 1].type !== 'paragraph_open' || tokens[i - 2].type !== 'list_item_open') continue;
    const first = inline.children?.[0];
    if (!first || first.type !== 'text') continue;
    const match = TASK_MARKER.exec(first.content);
    if (!match) continue;

    first.content = first.content.slice(match[0].length);
    const box = new state.Token('task_checkbox', 'input', 0);
    box.meta = { checked: match[1] !== ' ', index };
    inline.children!.unshift(box);
    // The marker is gone from the source text too, for code that reads `content`.
    inline.content = inline.content.slice(match[0].length);

    const item = tokens[i - 2];
    item.attrJoin('class', 'task-list-item');
    item.attrSet('data-task-list-item', 'true');
    item.attrSet('data-task-list-index', String(index));
    const list = listOpenOf(tokens, i - 2);
    if (list && !String(list.attrGet('class') ?? '').includes('contains-task-list')) list.attrJoin('class', 'contains-task-list');
    index++;
  }
}

/**
 * remark-gfm reads a single `~one~` as strikethrough too; markdown-it only
 * knows `~~two~~`. The text between needs no space at its edges.
 */
function singleTildeStrike(state: StateInline, silent: boolean): boolean {
  const src = state.src;
  const start = state.pos;
  if (src.charCodeAt(start) !== 0x7e || src.charCodeAt(start + 1) === 0x7e || src.charCodeAt(start - 1) === 0x7e) return false;
  const first = src.charCodeAt(start + 1);
  if (Number.isNaN(first) || first === 0x20 || first === 0x0a || first === 0x09) return false;
  for (let end = start + 1; end < state.posMax; end++) {
    const ch = src.charCodeAt(end);
    if (ch === 0x5c) { end++; continue; }
    if (ch !== 0x7e) continue;
    if (src.charCodeAt(end + 1) === 0x7e) { end++; continue; }
    const before = src.charCodeAt(end - 1);
    if (end === start + 1 || before === 0x20 || before === 0x0a || before === 0x09) return false;
    if (!silent) {
      state.push('s_open', 's', 1).markup = '~';
      const max = state.posMax;
      state.pos = start + 1;
      state.posMax = end;
      state.md.inline.tokenize(state);
      state.posMax = max;
      state.push('s_close', 's', -1).markup = '~';
    }
    state.pos = end + 1;
    return true;
  }
  return false;
}

export function createRenderer(options: RendererOptions): Renderer {
  // `html: true` only so the raw HTML is parsed as HTML: remark dropped it, so
  // both html rules below render nothing (comments, `<br>` and tags alike), and
  // nothing the page or the model wrote is injected as markup.
  const md = new MarkdownIt({ html: true, linkify: true, typographer: false });
  md.renderer.rules.html_block = () => '';
  md.renderer.rules.html_inline = () => '';
  md.inline.ruler.before('strikethrough', 'cerbo_strike', singleTildeStrike);
  // remark-gfm links a bare `www.example.com`; `fuzzyLink` would also link
  // `README.md` and `main.rs`, so only the `www.` form is added.
  md.linkify.add('www.', {
    validate(text, pos, self) {
      const re = ((self as unknown as { __wwwTail?: RegExp }).__wwwTail ??= new RegExp(
        '^(?:' + self.re.get_url_host_port().source + self.re.get_path().source + ')',
        'i',
      ));
      const match = re.exec(text.slice(pos));
      return match && /^[^/?#]*\./.test(match[0]) ? match[0].length : 0;
    },
    normalize(match) {
      match.url = 'http://www.' + match.url.replace(/^www\./i, '');
    },
  });
  // the old emoji plugin had no emoticon shortcuts (`:)`): only `:name:`.
  md.use(emoji, { shortcuts: {} });

  if (options.page) {
    md.use(anchor, {
      level: [1, 2, 3, 4, 5, 6],
      slugifyWithState: (title, state) => {
        const env = state.env as RenderEnv;
        return (env.slugger ??= new GithubSlugger()).slug(title);
      },
      failOnNonUnique: false,
      tabIndex: false,
    });
  }
  md.core.ruler.after('inline', 'cerbo_task_list', taskLists);
  if (options.cerbo) cerboRules(md, options.cerbo);

  const escape = md.utils.escapeHtml;

  md.renderer.rules.task_checkbox = (tokens, idx) => {
    const { checked, index } = tokens[idx].meta as { checked: boolean; index: number };
    // The chat shows the state but cannot toggle it.
    if (!options.page) return `<input type="checkbox" class="task-list-checkbox" disabled${checked ? ' checked' : ''}> `;
    return (
      `<input type="checkbox" class="task-list-checkbox" tabindex="0" value="${index}" ` +
      `data-task-list-checkbox="true" data-task-list-index="${index}" data-task-index="${index}"` +
      `${checked ? ' checked' : ''}> `
    );
  };

  // Mermaid keeps its source for `observeMermaid`; any other language becomes
  // a plain `pre` that the lazy highlighter finds by `data-lang`. The
  // `language-*` class stays on `code`, which the chat's copy button reads.
  md.renderer.rules.fence = (tokens, idx) => {
    const token = tokens[idx];
    const lang = md.utils.unescapeAll(token.info).trim().split(/\s+/)[0] ?? '';
    if (lang.toLowerCase() === 'mermaid') return `<div class="${MERMAID_CLASS}">${escape(token.content)}</div>\n`;
    if (!lang) return `<pre><code>${escape(token.content)}</code></pre>\n`;
    const name = escape(lang);
    return `<pre data-lang="${name}"><code class="language-${name}">${escape(token.content)}</code></pre>\n`;
  };

  return {
    render(markdown) {
      const env: RenderEnv = {};
      return md.render(markdown, env);
    },
    renderChunks(markdown, chunkChars) {
      const env: RenderEnv = {};
      const tokens = md.parse(markdown, env);
      // A top-level block ends where the nesting returns to level 0.
      const chunks: string[] = [];
      let from = 0;
      let size = 0;
      for (let i = 0; i < tokens.length; i++) {
        const t = tokens[i];
        size += t.content.length + 20;
        if (t.level === 0 && t.nesting <= 0 && size >= chunkChars) {
          chunks.push(md.renderer.render(tokens.slice(from, i + 1), md.options, env));
          from = i + 1;
          size = 0;
        }
      }
      if (from < tokens.length) chunks.push(md.renderer.render(tokens.slice(from), md.options, env));
      return chunks;
    },
  };
}
