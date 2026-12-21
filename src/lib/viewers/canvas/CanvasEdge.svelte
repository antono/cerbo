<script lang="ts">
  /**
   * An edge of the canvas (spec `canvas-editor`, "Edges"): a curve between
   * the sides it names, in its colour, with an arrow at each end that is an
   * `arrow`. An edge with no stored sides joins the sides of its cards that
   * face each other. Its label sits in the middle; a label that names a
   * property (a known CURIE or an IRI) is shown as a typed link. A
   * double-click on the edge or its label edits the label.
   */
  import { BaseEdge, EdgeLabel, getBezierPath, Position, useInternalNode, type EdgeProps } from '@xyflow/svelte';
  import { SIDES, type Side } from './canvas';
  import { colorValue, facingSides, labelIri, sidePoint } from './cards';
  import { canvasEditor } from './context';
  import type { FlowEdge } from './flow';

  let {
    id,
    source,
    target,
    sourceX,
    sourceY,
    targetX,
    targetY,
    sourcePosition,
    targetPosition,
    sourceHandleId,
    targetHandleId,
    markerStart,
    markerEnd,
    selected,
    data,
  }: EdgeProps<FlowEdge> = $props();

  const editor = canvasEditor();
  const sourceNode = useInternalNode(() => ({ id: source }));
  const targetNode = useInternalNode(() => ({ id: target }));

  const isSide = (v: unknown): v is Side => typeof v === 'string' && (SIDES as readonly string[]).includes(v);

  function box(node: typeof sourceNode.current) {
    if (!node) return null;
    const { x, y } = node.internals.positionAbsolute;
    return { x, y, width: node.measured.width ?? node.width ?? 0, height: node.measured.height ?? node.height ?? 0 };
  }

  /** Where the edge starts and ends: the stored sides, else the facing ones. */
  const ends = $derived.by(() => {
    const from = box(sourceNode.current);
    const to = box(targetNode.current);
    const fromSide = isSide(sourceHandleId) ? null : from && to ? facingSides(from, to).from : null;
    const toSide = isSide(targetHandleId) ? null : from && to ? facingSides(from, to).to : null;
    const s = fromSide && from ? { ...sidePoint(from, fromSide), position: fromSide as Position } : null;
    const t = toSide && to ? { ...sidePoint(to, toSide), position: toSide as Position } : null;
    return {
      sourceX: s?.x ?? sourceX,
      sourceY: s?.y ?? sourceY,
      sourcePosition: s?.position ?? sourcePosition,
      targetX: t?.x ?? targetX,
      targetY: t?.y ?? targetY,
      targetPosition: t?.position ?? targetPosition,
    };
  });

  const geometry = $derived(getBezierPath(ends));
  const stroke = $derived(colorValue(data?.edge.color) ?? 'var(--xy-edge-stroke)');
  const label = $derived(typeof data?.edge.label === 'string' ? data.edge.label : '');
  const iri = $derived(labelIri(label, editor.prefixes()));
  const markerId = $derived(`canvas-arrow-${id.replace(/[^\w-]/g, '_')}`);
</script>

<defs>
  {#if markerEnd}
    <marker id="{markerId}-end" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto">
      <path d="M0,0 L10,5 L0,10 z" fill={selected ? 'var(--primary)' : stroke} />
    </marker>
  {/if}
  {#if markerStart}
    <marker
      id="{markerId}-start"
      viewBox="0 0 10 10"
      refX="9"
      refY="5"
      markerWidth="7"
      markerHeight="7"
      orient="auto-start-reverse"
    >
      <path d="M0,0 L10,5 L0,10 z" fill={selected ? 'var(--primary)' : stroke} />
    </marker>
  {/if}
</defs>

<BaseEdge
  {id}
  path={geometry[0]}
  markerEnd={markerEnd ? `url(#${markerId}-end)` : undefined}
  markerStart={markerStart ? `url(#${markerId}-start)` : undefined}
  style="stroke: {selected ? 'var(--primary)' : stroke}; stroke-width: {selected ? 2.5 : 1.75};"
  ondblclick={() => editor.editLabel(id)}
/>

{#if label}
  <EdgeLabel x={geometry[1]} y={geometry[2]} selectEdgeOnClick>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <span
      class="edge-label nodrag nopan"
      class:typed={iri !== null}
      class:selected
      data-testid="canvas-edge-label"
      data-edge-id={id}
      title={iri ?? undefined}
      ondblclick={() => editor.editLabel(id)}
    >
      {label}
    </span>
  </EdgeLabel>
{/if}

<style>
  .edge-label {
    display: inline-block;
    max-width: 16rem;
    padding: 0.1rem 0.45rem;
    overflow: hidden;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    font-size: 0.8rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .edge-label.typed {
    border-color: color-mix(in srgb, var(--primary) 50%, var(--border));
    color: var(--primary);
    font-family: ui-monospace, monospace;
    text-decoration: underline dotted;
  }

  .edge-label.selected {
    border-color: var(--primary);
  }
</style>
