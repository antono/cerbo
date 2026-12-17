<script lang="ts">
  /**
   * The Schema view of an ontology (spec `ontology-viewer`, "Schema view"):
   * classes as nodes, subclass edges (hollow arrow to the parent) and
   * object-property edges from domain to range, labelled. Cytoscape draws it
   * on a canvas with pan, zoom and pinch; a tap on a node selects its class.
   *
   * The container carries `data-nodes`, `data-edges` and `data-selected`, and
   * its Cytoscape instance as the element's `cy` property, for tests.
   */
  import { onDestroy, onMount, untrack } from 'svelte';
  import type { Core, ElementDefinition, StylesheetJson } from 'cytoscape';
  import type { Schema } from './ontology';

  let { schema, selected, onSelect }: { schema: Schema; selected: string | null; onSelect: (iri: string) => void } = $props();

  let container = $state<HTMLDivElement | null>(null);
  let cy: Core | null = null;
  let failed = $state<string | null>(null);

  function cssVar(name: string, fallback: string): string {
    const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
    return value || fallback;
  }

  function style(): StylesheetJson {
    const fg = cssVar('--fg', '#222');
    const bg = cssVar('--bg', '#fff');
    const border = cssVar('--border', '#ccc');
    const muted = cssVar('--muted-foreground', '#888');
    const primary = cssVar('--primary', '#2563eb');
    return [
      {
        selector: 'node',
        style: {
          shape: 'round-rectangle',
          'background-color': bg,
          'border-width': 1,
          'border-color': border,
          label: 'data(label)',
          color: fg,
          'font-size': 12,
          'text-valign': 'center',
          'text-halign': 'center',
          width: 'data(w)',
          height: 28,
        },
      },
      { selector: 'node.external', style: { 'border-style': 'dashed', color: muted } },
      { selector: 'node:selected', style: { 'border-width': 2, 'border-color': primary, 'background-color': bg } },
      {
        selector: 'edge',
        style: {
          width: 1,
          'line-color': border,
          'target-arrow-color': border,
          'curve-style': 'bezier',
          'font-size': 10,
          color: muted,
          'text-background-color': bg,
          'text-background-opacity': 1,
          'text-background-padding': '2px',
        },
      },
      { selector: 'edge.subclass', style: { 'target-arrow-shape': 'triangle', 'target-arrow-fill': 'hollow', 'line-color': muted, 'target-arrow-color': muted } },
      { selector: 'edge.property', style: { 'target-arrow-shape': 'vee', 'line-style': 'dashed', label: 'data(label)' } },
    ];
  }

  function elements(s: Schema): ElementDefinition[] {
    return [
      ...s.nodes.map((n) => ({
        group: 'nodes' as const,
        data: { id: n.id, label: n.label, w: Math.max(48, n.label.length * 7 + 20) },
        classes: n.external ? 'external' : '',
      })),
      ...s.edges.map((e) => ({
        group: 'edges' as const,
        data: { id: e.id, source: e.source, target: e.target, label: e.label },
        classes: e.kind,
      })),
    ];
  }

  /** Lay out with parents on top: roots are nodes with no subclass edge going up. */
  function layout(c: Core) {
    const up = new Set(c.edges('.subclass').map((e) => e.source().id()));
    const roots = c.nodes().filter((n) => !up.has(n.id()));
    c.layout({
      name: 'breadthfirst',
      directed: false,
      // Cytoscape takes a collection here; its typings only name selectors.
      roots: roots.length > 0 ? (roots as unknown as string[]) : undefined,
      spacingFactor: 1.1,
      padding: 24,
      animate: false,
    }).run();
  }

  function showSelection(c: Core, iri: string | null, center: boolean) {
    c.$(':selected').unselect();
    if (!iri) return;
    const node = c.getElementById(iri);
    if (node.empty()) return;
    node.select();
    if (center) c.center(node);
  }

  function render(s: Schema) {
    if (!cy || !container) return;
    cy.batch(() => {
      cy!.elements().remove();
      cy!.add(elements(s));
    });
    cy.style(style());
    layout(cy);
    cy.fit(undefined, 24);
    showSelection(cy, untrack(() => selected), false);
    container.dataset.nodes = String(s.nodes.length);
    container.dataset.edges = String(s.edges.length);
  }

  onMount(() => {
    let alive = true;
    void (async () => {
      try {
        const cytoscape = (await import('cytoscape')).default;
        if (!alive || !container) return;
        cy = cytoscape({ container, elements: [], style: style(), wheelSensitivity: 0.3, minZoom: 0.1, maxZoom: 3 });
        (container as HTMLDivElement & { cy?: Core }).cy = cy;
        cy.on('tap', 'node', (event) => onSelect(event.target.id()));
        render(untrack(() => schema));
      } catch (e) {
        failed = String(e);
      }
    })();
    return () => {
      alive = false;
    };
  });

  onDestroy(() => {
    cy?.destroy();
    cy = null;
  });

  $effect(() => {
    const s = schema;
    untrack(() => render(s));
  });

  $effect(() => {
    const iri = selected;
    if (container) container.dataset.selected = iri ?? '';
    untrack(() => {
      if (cy) showSelection(cy, iri, true);
    });
  });
</script>

{#if failed}
  <div class="failed" role="alert">The schema could not be drawn: {failed}</div>
{/if}
<div class="schema" data-testid="ontology-schema" bind:this={container}></div>

<style>
  .schema {
    position: absolute;
    inset: 0;
    touch-action: none;
  }
  .failed {
    padding: 1rem;
    color: #ef4444;
  }
</style>
