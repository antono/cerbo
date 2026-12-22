<script lang="ts">
  /**
   * One message of the agent as rendered markdown (markdown-it, sanitized).
   */
  import { app, openCerboObjectIn } from '../stores.svelte';
  import { mermaid } from '../mermaid-plugin';
  import { zoomable } from '../zoom/zoomable';
  import { markdownTables } from '../markdown-tables';
  import { highlightCodeBlocks } from '../markdown/lazy-highlight';
  import { codeBlocks, linkAction, renderAgentMarkdown } from './markdown';

  let { text }: { text: string } = $props();

  // markdown-it renders synchronously and fast, so every chunk of a stream is
  // rendered at once; code is coloured lazily, from the cache for known blocks.
  let html = $derived(renderAgentMarkdown(text));
</script>

<div
  class="agent-markdown markdown-body"
  data-testid="agent-markdown"
  use:mermaid
  use:zoomable
  use:markdownTables
  use:codeBlocks
  use:highlightCodeBlocks
  use:linkAction={{ vaultId: () => app.activeVaultId, openObject: openCerboObjectIn }}
>
  <!-- eslint-disable-next-line svelte/no-at-html-tags -- sanitized in renderAgentMarkdown -->
  {@html html}
</div>

<style>
  .agent-markdown {
    overflow-wrap: anywhere;
  }

  .agent-markdown :global(> :first-child) {
    margin-top: 0;
  }

  .agent-markdown :global(> :last-child) {
    margin-bottom: 0;
  }

  .agent-markdown :global(p),
  .agent-markdown :global(ul),
  .agent-markdown :global(ol),
  .agent-markdown :global(pre),
  .agent-markdown :global(.md-table),
  .agent-markdown :global(blockquote) {
    margin: 0.4em 0;
  }

  .agent-markdown :global(ul),
  .agent-markdown :global(ol) {
    padding-left: 1.3em;
  }

  .agent-markdown :global(ul) {
    list-style: disc;
  }

  .agent-markdown :global(ol) {
    list-style: decimal;
  }

  .agent-markdown :global(h1),
  .agent-markdown :global(h2),
  .agent-markdown :global(h3),
  .agent-markdown :global(h4) {
    margin: 0.6em 0 0.3em;
    font-weight: 600;
    line-height: 1.25;
  }

  .agent-markdown :global(h1) {
    font-size: 1.2em;
  }

  .agent-markdown :global(h2) {
    font-size: 1.1em;
  }

  .agent-markdown :global(h3),
  .agent-markdown :global(h4) {
    font-size: 1em;
  }

  .agent-markdown :global(a) {
    color: var(--primary);
    text-decoration: underline;
    cursor: pointer;
  }

  .agent-markdown :global(code) {
    padding: 0.05em 0.3em;
    border-radius: 4px;
    background: var(--accent);
    font-size: 0.92em;
  }

  .agent-markdown :global(pre) {
    padding: 0.5em 0.6em;
    border-radius: var(--radius);
    background: var(--accent);
    overflow-x: auto;
    font-size: 0.75rem;
  }

  .agent-markdown :global(.code-block) {
    margin: 0.4em 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    overflow: hidden;
  }

  .agent-markdown :global(.code-block pre) {
    margin: 0;
    border-radius: 0;
  }

  .agent-markdown :global(.code-head) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 22px;
    padding: 0 0.2rem 0 0.6em;
    border-bottom: 1px solid var(--border);
    background: var(--bg);
    color: var(--muted-foreground);
    font-size: 0.68rem;
  }

  .agent-markdown :global(.code-copy) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: inherit;
    cursor: pointer;
  }

  .agent-markdown :global(.code-copy:hover),
  .agent-markdown :global(.code-copy:focus-visible) {
    background: var(--accent-hover);
    color: var(--fg);
    outline: none;
  }

  .agent-markdown :global(pre code) {
    padding: 0;
    background: none;
  }

  .agent-markdown :global(table) {
    border-collapse: collapse;
    font-size: 0.75rem;
  }

  .agent-markdown :global(th),
  .agent-markdown :global(td) {
    padding: 0.2em 0.5em;
    border: 1px solid var(--border);
    text-align: left;
  }

  .agent-markdown :global(th) {
    background: var(--accent);
    font-weight: 600;
  }

  .agent-markdown :global(img) {
    max-width: 100%;
    height: auto;
    border-radius: var(--radius);
  }

  .agent-markdown :global(blockquote) {
    padding-left: 0.6em;
    border-left: 3px solid var(--border);
    color: var(--muted-foreground);
  }

  .agent-markdown :global(hr) {
    margin: 0.6em 0;
    border: 0;
    border-top: 1px solid var(--border);
  }
</style>
