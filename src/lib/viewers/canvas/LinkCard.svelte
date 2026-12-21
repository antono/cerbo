<script lang="ts">
  /**
   * A link card: the web page's address, which opens it in the browser
   * (spec `canvas-editor`, "Card content").
   */
  import { Globe } from 'lucide-svelte';
  import type { NodeProps } from '@xyflow/svelte';
  import CardFrame from './CardFrame.svelte';
  import { canvasEditor } from './context';
  import type { FlowNode } from './flow';

  let { id, data, selected }: NodeProps<FlowNode> = $props();

  const editor = canvasEditor();
  const url = $derived(typeof data.card.url === 'string' ? data.card.url : '');
  const host = $derived.by(() => {
    try {
      return new URL(url).host;
    } catch {
      return '';
    }
  });
</script>

<CardFrame {id} type="link" {selected} color={data.card.color}>
  <div class="link-card" data-testid="canvas-link-card">
    {#if host}<span class="host"><Globe size={14} aria-hidden="true" />{host}</span>{/if}
    <button
      type="button"
      class="url nodrag"
      data-testid="canvas-link-url"
      title="Open {url}"
      onclick={() => editor.openLink(url)}
    >
      {url}
    </button>
  </div>
</CardFrame>

<style>
  .link-card {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    height: 100%;
    padding: 0.5rem 0.75rem;
    overflow: hidden;
  }

  .host {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    color: var(--muted-foreground);
    font-size: 0.8rem;
  }

  .url {
    padding: 0;
    border: 0;
    background: none;
    color: var(--primary);
    font: inherit;
    font-size: 0.9rem;
    text-align: left;
    overflow-wrap: anywhere;
    cursor: pointer;
  }

  .url:hover,
  .url:focus-visible {
    text-decoration: underline;
  }
</style>
