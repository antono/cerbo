<script lang="ts">
  /**
   * A group: a tinted box with its label above it, behind the cards inside
   * it (spec `canvas-editor`, "Groups and colours are kept"). The editor
   * draws groups but makes none; dragging one drags the cards inside it.
   */
  import type { NodeProps } from '@xyflow/svelte';
  import CardFrame from './CardFrame.svelte';
  import type { FlowNode } from './flow';

  let { id, data, selected }: NodeProps<FlowNode> = $props();

  const label = $derived(typeof data.card.label === 'string' ? data.card.label : '');
</script>

<CardFrame {id} type="group" group {selected} color={data.card.color}>
  {#if label}<span class="label" data-testid="canvas-group-label">{label}</span>{/if}
</CardFrame>

<style>
  .label {
    position: absolute;
    bottom: 100%;
    left: 0;
    max-width: 100%;
    margin-bottom: 4px;
    padding: 0.1rem 0.45rem;
    overflow: hidden;
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--fg);
    font-size: 0.85rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
