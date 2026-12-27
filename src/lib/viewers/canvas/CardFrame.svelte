<script lang="ts">
  /**
   * The frame of a card on the canvas: its border and fill in the card's
   * colour, resize handles while it is selected, and a connection handle on
   * each side (`top`, `right`, `bottom`, `left`, the edge's `fromSide` and
   * `toSide`). Every handle is a source: the board runs in loose mode, so an
   * edge may start or end at any of them. A group's handles are hidden and
   * take no new edges, but they are there: Svelte Flow draws an edge only
   * between handles, and an edge from another tool may end at a group.
   */
  import type { Snippet } from 'svelte';
  import { Handle, NodeResizer, Position } from '@xyflow/svelte';
  import { SIDES, type Side } from './canvas';
  import { colorValue } from './cards';
  import { canvasEditor } from './context';

  let {
    id,
    type,
    selected = false,
    color,
    group = false,
    ondblclick,
    children,
  }: {
    id: string;
    type: string;
    selected?: boolean;
    color?: unknown;
    /** A group: no fill of its own, only a tint, and hidden handles. */
    group?: boolean;
    ondblclick?: (e: MouseEvent) => void;
    children: Snippet;
  } = $props();

  const editor = canvasEditor();
  const tint = $derived(colorValue(color));

  const POSITION: Record<Side, Position> = {
    top: Position.Top,
    right: Position.Right,
    bottom: Position.Bottom,
    left: Position.Left,
  };
</script>

<NodeResizer
  isVisible={selected && editor.editing()}
  minWidth={group ? 80 : 40}
  minHeight={group ? 60 : 30}
  handleClass="canvas-resize-handle"
  lineClass="canvas-resize-line"
  onResizeEnd={() => editor.relayout()}
/>
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="card"
  class:group
  class:selected
  class:tinted={tint !== null}
  style:--card-color={tint}
  data-testid="canvas-card"
  data-card-id={id}
  data-card-type={type}
  {ondblclick}
>
  {@render children()}
</div>
{#each SIDES as side (side)}
  <Handle
    type="source"
    id={side}
    position={POSITION[side]}
    isConnectable={!group}
    class={group ? 'canvas-handle canvas-group-handle' : 'canvas-handle'}
    data-testid={group ? 'canvas-group-handle' : 'canvas-handle'}
    data-side={side}
  />
{/each}

<style>
  .card {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.08);
  }

  .card.tinted {
    border-color: var(--card-color);
    background: color-mix(in srgb, var(--card-color) 10%, var(--bg));
  }

  .card.group {
    overflow: visible;
    border: 2px dashed var(--border);
    background: color-mix(in srgb, var(--border) 18%, transparent);
    box-shadow: none;
  }

  .card.group.tinted {
    border-color: var(--card-color);
    background: color-mix(in srgb, var(--card-color) 8%, transparent);
  }

  .card.selected {
    outline: 2px solid var(--primary);
    outline-offset: 1px;
  }

  :global(.canvas-handle.svelte-flow__handle) {
    width: 10px;
    height: 10px;
    border: 2px solid var(--bg);
    background: var(--primary);
    opacity: 0;
    transition: opacity 0.1s;
  }

  :global(.svelte-flow__node:hover .canvas-handle.svelte-flow__handle),
  :global(.svelte-flow__node.selected .canvas-handle.svelte-flow__handle),
  :global(.svelte-flow.connecting .canvas-handle.svelte-flow__handle) {
    opacity: 1;
  }

  :global(.canvas-group-handle.canvas-handle.svelte-flow__handle) {
    opacity: 0 !important;
    pointer-events: none;
  }

  /* A finger needs a larger handle than a mouse pointer. */
  @media (pointer: coarse), (any-pointer: coarse) and (max-width: 768px) {
    :global(.canvas-handle.svelte-flow__handle) {
      width: 18px;
      height: 18px;
    }
  }

  :global(.canvas-resize-handle.svelte-flow__resize-control.handle) {
    width: 9px;
    height: 9px;
    border: 1px solid var(--bg);
    border-radius: 2px;
    background: var(--primary);
  }

  :global(.canvas-resize-line.svelte-flow__resize-control.line) {
    border-color: transparent;
  }
</style>
