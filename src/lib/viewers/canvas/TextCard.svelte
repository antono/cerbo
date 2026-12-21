<script lang="ts">
  /**
   * A text card: its Markdown rendered with the app's renderer (spec
   * `canvas-editor`, "Card content"), sanitized as the agent's replies are,
   * since an imported board may hold any text. Links open as in the agent
   * chat; a double-click edits the text.
   */
  import type { NodeProps } from '@xyflow/svelte';
  import { openCerboObjectIn } from '../../stores.svelte';
  import { linkAction, renderAgentMarkdown } from '../../agent/markdown';
  import CardFrame from './CardFrame.svelte';
  import { canvasEditor } from './context';
  import type { FlowNode } from './flow';

  let { id, data, selected }: NodeProps<FlowNode> = $props();

  const editor = canvasEditor();
  const text = $derived(typeof data.card.text === 'string' ? data.card.text : '');
  const html = $derived(renderAgentMarkdown(text));
</script>

<CardFrame {id} type="text" {selected} color={data.card.color} ondblclick={() => editor.editText(id)}>
  <div
    class="card-markdown"
    data-testid="canvas-text"
    use:linkAction={{ vaultId: () => editor.vaultId(), openObject: openCerboObjectIn }}
  >
    <!-- eslint-disable-next-line svelte/no-at-html-tags -- sanitized in renderAgentMarkdown -->
    {@html html}
  </div>
</CardFrame>

<style>
  .card-markdown {
    height: 100%;
    overflow: hidden;
    padding: 0.5rem 0.75rem;
    font-size: 0.9rem;
    line-height: 1.45;
    overflow-wrap: anywhere;
  }

  .card-markdown :global(> :first-child) {
    margin-top: 0;
  }

  .card-markdown :global(p),
  .card-markdown :global(ul),
  .card-markdown :global(ol),
  .card-markdown :global(pre),
  .card-markdown :global(blockquote) {
    margin: 0.35em 0;
  }

  .card-markdown :global(ul),
  .card-markdown :global(ol) {
    padding-left: 1.3em;
  }

  .card-markdown :global(ul) {
    list-style: disc;
  }

  .card-markdown :global(ol) {
    list-style: decimal;
  }

  .card-markdown :global(h1),
  .card-markdown :global(h2),
  .card-markdown :global(h3),
  .card-markdown :global(h4) {
    margin: 0.5em 0 0.25em;
    font-weight: 600;
    line-height: 1.25;
  }

  .card-markdown :global(h1) {
    font-size: 1.25em;
  }

  .card-markdown :global(h2) {
    font-size: 1.12em;
  }

  .card-markdown :global(a) {
    color: var(--primary);
    text-decoration: underline;
    cursor: pointer;
  }

  .card-markdown :global(code) {
    padding: 0.05em 0.3em;
    border-radius: 4px;
    background: var(--accent);
    font-size: 0.9em;
  }

  .card-markdown :global(pre) {
    padding: 0.4em 0.5em;
    border-radius: var(--radius);
    background: var(--accent);
    overflow: hidden;
    font-size: 0.75rem;
  }

  .card-markdown :global(blockquote) {
    padding-left: 0.6em;
    border-left: 3px solid var(--border);
    color: var(--muted-foreground);
  }

  .card-markdown :global(img) {
    max-width: 100%;
    height: auto;
  }
</style>
