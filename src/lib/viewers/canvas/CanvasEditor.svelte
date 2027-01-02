<script lang="ts">
  /**
   * The board of a canvas and its editing (spec `canvas-editor`, design D6):
   * Svelte Flow shows the cards and edges as `flow.ts` maps them, and every
   * change is saved shortly after the last one as `canvas_edit` operations
   * against the version last read (`boardOps`, design D5). A save refused
   * because the canvas changed meanwhile reads it again and says so; a change
   * made outside the app (an agent, a sync) is shown while nothing is being
   * edited.
   *
   * Needs a `SvelteFlowProvider` around it (the toolbar zooms the board).
   */
  import { onDestroy, onMount, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import {
    Background,
    BackgroundVariant,
    ConnectionMode,
    SvelteFlow,
    useSvelteFlow,
    type Connection,
    type EdgeTypes,
    type NodeTypes,
  } from '@xyflow/svelte';
  import '@xyflow/svelte/dist/style.css';
  import { FilePlus2, Link, Maximize, Pencil, Trash2, Type, Waypoints, ZoomIn, ZoomOut } from 'lucide-svelte';
  import { Button } from '#lib/components/ui/button/index.js';
  import { app, onEditorLeave, reportUnsaved, openCerboObject } from '../../stores.svelte';
  import type { LinkCandidate } from '../../link-picker';
  import { localObjectUri } from '../../cerbo-uri';
  import type { ViewerProps } from '../registry';
  import ViewerHeader from '../ViewerHeader.svelte';
  import CanvasEdge from './CanvasEdge.svelte';
  import CanvasTextDialog from './CanvasTextDialog.svelte';
  import FileCard from './FileCard.svelte';
  import GroupCard from './GroupCard.svelte';
  import LinkCard from './LinkCard.svelte';
  import ObjectPickerDialog from './ObjectPickerDialog.svelte';
  import TextCard from './TextCard.svelte';
  import {
    isStale,
    newId,
    SIDES,
    type CanvasCard,
    type CanvasData,
    type CanvasEdge as CanvasEdgeData,
    type CanvasEditResult,
    type CardType,
  } from './canvas';
  import { CARD_SIZE, centeredBox, normalizeUrl, textCardHeight, withoutElements } from './cards';
  import { setCanvasEditor } from './context';
  import {
    BOARD_MAX_ZOOM,
    BOARD_MIN_ZOOM,
    boardOps,
    canvasToFlow,
    edgeToFlow,
    pinchWheelFactor,
    reparent,
    zoomViewportAt,
    type FlowEdge,
    type FlowNode,
  } from './flow';

  let { object }: ViewerProps = $props();

  /** How long after the last change the board is saved. */
  const SAVE_DELAY_MS = 500;
  /** Free space around a fitted board. A bare number would be pixels. */
  const FIT_PADDING = '5%';
  /** How often the canvas is read again to show changes made outside the app. */
  const POLL_MS = 2000;

  const nodeTypes: NodeTypes = { text: TextCard, file: FileCard, link: LinkCard, group: GroupCard };
  const edgeTypes: EdgeTypes = { canvas: CanvasEdge };

  const flow = useSvelteFlow<FlowNode, FlowEdge>();
  // The viewer is made anew for another canvas (`{#key}` in CanvasViewer).
  const uuid = untrack(() => object.uuid);

  /** The canvas as last read or saved: what the board is diffed against. */
  let base = $state.raw<CanvasData | null>(null);
  let nodes = $state.raw<FlowNode[]>([]);
  let edges = $state.raw<FlowEdge[]>([]);
  let loadError = $state<string | null>(null);
  /** Said under the toolbar: a refused save, a reload, a link that would not open. */
  let message = $state<string | null>(null);
  let container = $state<HTMLDivElement | null>(null);
  let editorEl = $state<HTMLDivElement | null>(null);

  type Dialog =
    | { kind: 'text'; id: string | null; value: string }
    | { kind: 'link'; value: string; error: string | null }
    | { kind: 'label'; id: string; value: string }
    | { kind: 'object' };
  let dialog = $state<Dialog | null>(null);

  const narrow = $derived(app.widthClass === 'narrow');
  const editing = $derived(app.editorTab === 'write');
  const selectedNodes = $derived(nodes.filter((n) => n.selected));
  const selectedEdges = $derived(edges.filter((e) => e.selected));
  const hasSelection = $derived(selectedNodes.length + selectedEdges.length > 0);
  /** What Edit changes: the one selected text card or edge. */
  const editable = $derived.by(() => {
    if (selectedNodes.length + selectedEdges.length !== 1) return null;
    if (selectedEdges.length === 1) return { kind: 'label' as const, id: selectedEdges[0].id };
    const n = selectedNodes[0];
    return n.type === 'text' ? { kind: 'text' as const, id: n.id } : null;
  });

  // ── Reading ──────────────────────────────────────────────────────────────

  /** Show `data` on the board; the selection stays on cards and edges still there. */
  function show(data: CanvasData) {
    const picked = new Set([...nodes, ...edges].filter((x) => x.selected).map((x) => x.id));
    const next = canvasToFlow(data);
    base = data;
    // Another program may have brought back the version before the last save;
    // the same change is then a new one.
    lastSent = '';
    nodes = next.nodes.map((n) => (picked.has(n.id) ? { ...n, selected: true } : n));
    edges = next.edges.map((e) => (picked.has(e.id) ? { ...e, selected: true } : e));
    tellUnsaved();
  }

  async function load() {
    try {
      show(await invoke<CanvasData>('canvas_read', { uuid }));
      loadError = null;
    } catch (e) {
      if (!base) loadError = String(e);
      // Why a save failed says more than that reading failed after it.
      else message ??= String(e);
    }
  }

  // ── Saving ───────────────────────────────────────────────────────────────

  let timer: ReturnType<typeof setTimeout> | null = null;
  let saving = false;
  /** The save on its way, so leaving the canvas can wait for it. */
  let inflight: Promise<void> | null = null;
  /**
   * The version and operations of the last save, so a save that changes
   * nothing is not sent again and again. The version is part of it: the same
   * operations against a newer read (an outside change shown meanwhile) are
   * a new change and are sent.
   */
  let lastSent = '';

  /** Whether a change waits to be saved or is being edited. */
  function busy(): boolean {
    return timer !== null || saving || dialog !== null || nodes.some((n) => n.dragging);
  }

  /** Text typed in an open dialog that is not on the board yet. */
  let drafting = false;
  let toldUnsaved = false;

  /** Tell the application whether leaving now would lose something. */
  function tellUnsaved() {
    const now = drafting || (base !== null && boardOps(base, nodes, edges).length > 0);
    if (now === toldUnsaved) return;
    toldUnsaved = now;
    reportUnsaved(uuid, now);
  }

  function onDraft(changed: boolean) {
    drafting = changed;
    tellUnsaved();
  }

  function schedule() {
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => void save(), SAVE_DELAY_MS);
  }

  /** Save the board's changes; `now` saves even in the middle of a drag (leaving). */
  async function save(now = false) {
    timer = null;
    const read = base;
    if (!read) return;
    // Not in the middle of a drag, nor while a save is on its way.
    if (saving || (!now && nodes.some((n) => n.dragging))) {
      schedule();
      return;
    }
    const ops = boardOps(read, nodes, edges);
    if (ops.length === 0) return;
    const sent = `${read.version}|${JSON.stringify(ops)}`;
    if (sent === lastSent) return;
    saving = true;
    const run = (async () => {
      try {
        const result = await invoke<CanvasEditResult>('canvas_edit', { uuid, ops, baseVersion: read.version });
        base = result.canvas;
        lastSent = sent;
        message = null;
      } catch (e) {
        lastSent = '';
        message = isStale(e)
          ? 'The canvas was changed elsewhere, so your last change was not saved. It shows the saved canvas again.'
          : `Not saved: ${String(e)}`;
        saving = false;
        await load();
      } finally {
        saving = false;
        tellUnsaved();
      }
    })();
    inflight = run;
    try {
      await run;
    } finally {
      if (inflight === run) inflight = null;
    }
  }

  /**
   * Save at once what waits (leaving the canvas, quitting the app): wait for
   * a save on its way, then save what changed meanwhile, until nothing waits.
   * Bounded, so a save that cannot take hold never keeps the app from leaving.
   */
  async function flush() {
    for (let round = 0; round < 3; round++) {
      if (inflight) await inflight;
      const waiting = timer !== null;
      if (timer) clearTimeout(timer);
      timer = null;
      if (!waiting && (!base || boardOps(base, nodes, edges).length === 0)) return;
      await save(true);
    }
  }

  // Any change of the board waits for the next save; one that changes no
  // card or edge (a selection, a measurement) gives no operations.
  $effect(() => {
    void nodes;
    void edges;
    untrack(() => {
      if (!base) return;
      schedule();
      // Once told, the save says when it is over.
      if (!toldUnsaved) tellUnsaved();
    });
  });

  onMount(() => {
    void load();
    // Changes made outside the app: read again while nothing is being edited
    // and the window is visible.
    const poll = setInterval(async () => {
      if (!base || busy() || document.visibilityState !== 'visible') return;
      try {
        const data = await invoke<CanvasData>('canvas_read', { uuid });
        if (!base || busy()) return;
        // A save failed, and the canvas can be read again: try once more.
        if (boardOps(base, nodes, edges).length > 0) return schedule();
        if (data.version === base.version) return;
        show(data);
      } catch {
        // Gone or unreadable: the next open says why.
      }
    }, POLL_MS);
    const offLeave = onEditorLeave(async () => {
      await flush();
      if (drafting) throw new Error('The text in the open dialog is not on the canvas yet.');
    });
    return () => {
      clearInterval(poll);
      offLeave();
    };
  });

  onDestroy(() => void flush());

  // ── The cards' requests ──────────────────────────────────────────────────

  setCanvasEditor({
    editText: (id) => {
      if (app.editorTab !== 'write') return;
      const card = nodes.find((n) => n.id === id)?.data.card;
      dialog = { kind: 'text', id, value: typeof card?.text === 'string' ? card.text : '' };
    },
    editLabel: (id) => {
      if (app.editorTab !== 'write') return;
      const edge = edges.find((e) => e.id === id)?.data?.edge;
      dialog = { kind: 'label', id, value: typeof edge?.label === 'string' ? edge.label : '' };
    },
    openObject: (target) => void openCerboObject(target),
    openLink: (url) => {
      openUrl(url).catch((e) => (message = String(e)));
    },
    relayout: () => {
      nodes = reparent(nodes);
    },
    editing: () => app.editorTab === 'write',
    vaultId: () => app.activeVaultId,
    prefixes: () => app.prefixMap,
  });

  // Leaving edit mode closes a dialog it opened and drops the selection.
  let wasEditing = untrack(() => editing);
  $effect(() => {
    const now = editing;
    if (!now && wasEditing) {
      untrack(() => {
        dialog = null;
        if (nodes.some((n) => n.selected)) nodes = nodes.map((n) => (n.selected ? { ...n, selected: false } : n));
        if (edges.some((e) => e.selected)) edges = edges.map((e) => (e.selected ? { ...e, selected: false } : e));
      });
    }
    wasEditing = now;
  });

  // ── Changing the board ───────────────────────────────────────────────────

  /** The middle of the visible board, in board coordinates. */
  function viewCenter(): { x: number; y: number } {
    const r = container?.getBoundingClientRect();
    if (!r) return { x: 0, y: 0 };
    return flow.screenToFlowPosition({ x: r.left + r.width / 2, y: r.top + r.height / 2 });
  }

  /** Put a new card of `type` in the middle of the view, selected alone. */
  function addCard(type: Exclude<CardType, 'group'>, fields: Record<string, unknown>, size = CARD_SIZE[type]) {
    const card: CanvasCard = { id: newId(), type, ...centeredBox(viewCenter(), size), ...fields };
    const node: FlowNode = {
      id: card.id,
      type,
      position: { x: card.x, y: card.y },
      width: card.width,
      height: card.height,
      data: { card },
      selected: true,
    };
    nodes = reparent([...nodes.map((n) => (n.selected ? { ...n, selected: false } : n)), node]);
    edges = edges.map((e) => (e.selected ? { ...e, selected: false } : e));
  }

  function setText(id: string, text: string) {
    nodes = nodes.map((n) => (n.id === id ? { ...n, data: { card: { ...n.data.card, text } } } : n));
  }

  function setLabel(id: string, label: string) {
    edges = edges.map((e) => {
      if (e.id !== id || !e.data) return e;
      const edge = { ...e.data.edge };
      const next: FlowEdge = { ...e, data: { edge } };
      if (label) {
        edge.label = label;
        next.label = label;
      } else {
        delete edge.label;
        delete next.label;
      }
      return next;
    });
  }

  /** Delete the selected cards and edges; a card takes its edges with it. */
  function deleteSelected() {
    const cards = new Set(selectedNodes.map((n) => n.id));
    const links = new Set(selectedEdges.map((e) => e.id));
    if (cards.size + links.size === 0) return;
    const next = withoutElements(nodes, edges, cards, links);
    nodes = next.nodes;
    edges = next.edges;
  }

  function editSelected() {
    const target = editable;
    if (!target) return;
    if (target.kind === 'text') {
      const card = nodes.find((n) => n.id === target.id)?.data.card;
      dialog = { kind: 'text', id: target.id, value: typeof card?.text === 'string' ? card.text : '' };
    } else {
      const edge = edges.find((e) => e.id === target.id)?.data?.edge;
      dialog = { kind: 'label', id: target.id, value: typeof edge?.label === 'string' ? edge.label : '' };
    }
  }

  /** A new edge drawn between two handles, with its sides (spec "Edges"). */
  function connect(c: Connection): FlowEdge {
    const side = (h: string | null | undefined) => (h && (SIDES as readonly string[]).includes(h) ? h : undefined);
    const edge: CanvasEdgeData = { id: newId(), fromNode: c.source, toNode: c.target };
    const fromSide = side(c.sourceHandle);
    const toSide = side(c.targetHandle);
    if (fromSide) edge.fromSide = fromSide;
    if (toSide) edge.toSide = toSide;
    return edgeToFlow(edge);
  }

  // ── Dialogs ──────────────────────────────────────────────────────────────

  function saveText(value: string) {
    const d = dialog;
    if (d?.kind !== 'text') return;
    dialog = null;
    if (d.id) setText(d.id, value);
    else addCard('text', { text: value }, { width: CARD_SIZE.text.width, height: textCardHeight(value) });
  }

  function saveLink(value: string) {
    const url = normalizeUrl(value);
    if (!url) {
      dialog = { kind: 'link', value, error: 'Type a web address, such as example.org.' };
      return;
    }
    dialog = null;
    addCard('link', { url });
  }

  function saveLabel(value: string) {
    const d = dialog;
    if (d?.kind !== 'label') return;
    dialog = null;
    setLabel(d.id, value.trim());
  }

  function pickObject(o: LinkCandidate) {
    dialog = null;
    addCard('file', { file: localObjectUri(o.uuid) });
  }

  function closeDialog() {
    dialog = null;
  }

  /** Whether the person moved or zoomed the view since the board was fitted. */
  let moved = false;

  /** A drag to the border moves the view without saying so. */
  function keepView() {
    moved = true;
  }

  function fit(duration = 0) {
    moved = false;
    return flow.fitView({ padding: FIT_PADDING, duration });
  }

  // A panel that opens beside the board, or a window that gets its size late,
  // would cut a board that was fitted before.
  $effect(() => {
    const el = container;
    if (!el) return;
    let width = el.clientWidth;
    let height = el.clientHeight;
    const watch = new ResizeObserver(() => {
      if (el.clientWidth === width && el.clientHeight === height) return;
      width = el.clientWidth;
      height = el.clientHeight;
      // After Svelte Flow has measured itself.
      if (!moved && base && width > 0 && height > 0) requestAnimationFrame(() => void fit());
    });
    watch.observe(el);
    return () => watch.disconnect();
  });

  /** Zoom the board by `factor` around the middle of the visible area. */
  function zoomBoard(factor: number) {
    moved = true;
    const board = container?.getBoundingClientRect();
    const at = { x: (board?.width ?? 0) / 2, y: (board?.height ?? 0) / 2 };
    const next = zoomViewportAt(flow.getViewport(), factor, at);
    void flow.setViewport(next, { duration: 150 });
  }

  // ── Pinch and Ctrl+wheel zoom the board, never the interface ─────────────

  /**
   * Capture phase on the whole editor: Svelte Flow ignores ctrl+wheel over a
   * card (`nopan`), and the WebView would otherwise zoom its own page.
   */
  function pinchWheel(e: WheelEvent) {
    if (!e.ctrlKey && !e.metaKey) return;
    e.preventDefault();
    e.stopPropagation();
    const board = container?.getBoundingClientRect();
    if (!board) return;
    moved = true;
    const at = {
      x: Math.min(board.width, Math.max(0, e.clientX - board.left)),
      y: Math.min(board.height, Math.max(0, e.clientY - board.top)),
    };
    const next = zoomViewportAt(flow.getViewport(), pinchWheelFactor(e.deltaY, e.deltaMode), at);
    void flow.setViewport(next);
  }

  $effect(() => {
    const el = editorEl;
    if (!el) return;
    el.addEventListener('wheel', pinchWheel, { passive: false, capture: true });
    return () => el.removeEventListener('wheel', pinchWheel, { capture: true });
  });
</script>

<div class="canvas-editor" class:narrow class:editing bind:this={editorEl} data-testid="canvas-viewer" data-mode={editing ? 'write' : 'preview'}>
  <ViewerHeader {object} icon={Waypoints} />
  <div class="toolbar" role="toolbar" aria-label="Canvas" data-testid="canvas-toolbar">
    {#if editing}
      <Button
        variant="ghost"
        size={narrow ? 'icon' : 'sm'}
        data-testid="canvas-add-text"
        aria-label="Add text"
        title="Add a text card"
        disabled={!base}
        onclick={() => (dialog = { kind: 'text', id: null, value: '' })}
      >
        <Type />{#if !narrow}Text{/if}
      </Button>
      <Button
        variant="ghost"
        size={narrow ? 'icon' : 'sm'}
        data-testid="canvas-add-object"
        aria-label="Add object"
        title="Add a card for a note or object"
        disabled={!base}
        onclick={() => (dialog = { kind: 'object' })}
      >
        <FilePlus2 />{#if !narrow}Object{/if}
      </Button>
      <Button
        variant="ghost"
        size={narrow ? 'icon' : 'sm'}
        data-testid="canvas-add-link"
        aria-label="Add link"
        title="Add a card for a web page"
        disabled={!base}
        onclick={() => (dialog = { kind: 'link', value: '', error: null })}
      >
        <Link />{#if !narrow}Link{/if}
      </Button>
      <span class="sep" aria-hidden="true"></span>
      <Button
        variant="ghost"
        size="icon"
        data-testid="canvas-edit"
        aria-label="Edit"
        title="Edit the selected text card or edge label"
        disabled={!editable}
        onclick={editSelected}
      >
        <Pencil />
      </Button>
      <Button
        variant="ghost"
        size="icon"
        data-testid="canvas-delete"
        aria-label="Delete"
        title="Delete the selected cards and edges (Delete)"
        disabled={!hasSelection}
        onclick={deleteSelected}
      >
        <Trash2 />
      </Button>
      <span class="sep" aria-hidden="true"></span>
    {/if}
    <Button variant="ghost" size="icon" data-testid="canvas-zoom-in" aria-label="Zoom in" title="Zoom in" onclick={() => zoomBoard(1.2)}>
      <ZoomIn />
    </Button>
    <Button variant="ghost" size="icon" data-testid="canvas-zoom-out" aria-label="Zoom out" title="Zoom out" onclick={() => zoomBoard(1 / 1.2)}>
      <ZoomOut />
    </Button>
    <Button
      variant="ghost"
      size="icon"
      data-testid="canvas-fit"
      aria-label="Fit view"
      title="Fit the board into view"
      onclick={() => void fit(200)}
    >
      <Maximize />
    </Button>
  </div>
  {#if message}
    <p class="message" role="status" data-testid="canvas-message">{message}</p>
  {/if}
  <div class="board" bind:this={container} data-testid="canvas-board">
    {#if loadError}
      <p class="load-error" role="alert" data-testid="canvas-load-error">{loadError}</p>
    {:else if base}
      <SvelteFlow
        bind:nodes
        bind:edges
        {nodeTypes}
        {edgeTypes}
        class="canvas-flow"
        fitView
        fitViewOptions={{ padding: FIT_PADDING }}
        minZoom={BOARD_MIN_ZOOM}
        maxZoom={BOARD_MAX_ZOOM}
        connectionMode={ConnectionMode.Loose}
        nodesDraggable={editing}
        nodesConnectable={editing}
        elementsSelectable={editing}
        panOnScroll
        zoomOnDoubleClick={false}
        elevateNodesOnSelect={false}
        deleteKey={editing ? ['Delete', 'Backspace'] : []}
        onlyRenderVisibleElements={nodes.length > 200}
        onmovestart={(event) => {
          // Without an event the view was moved by the program.
          if (event) moved = true;
        }}
        onnodedragstart={keepView}
        onselectiondragstart={keepView}
        onselectionstart={keepView}
        onconnectstart={keepView}
        onbeforeconnect={connect}
        onbeforedelete={async () => {
          if (editing) deleteSelected();
          return false;
        }}
        onnodedragstop={() => {
          nodes = reparent(nodes);
        }}
      >
        <Background variant={BackgroundVariant.Dots} gap={24} />
      </SvelteFlow>
      {#if nodes.length === 0}
        <p class="empty" data-testid="canvas-empty">
          {editing
            ? 'An empty canvas. Add a text, an object or a link card from the toolbar.'
            : 'An empty canvas.'}
        </p>
      {/if}
    {/if}
  </div>
</div>

{#if dialog?.kind === 'text'}
  <CanvasTextDialog
    title={dialog.id ? 'Edit text' : 'Add text'}
    label="Text of the card (Markdown)"
    value={dialog.value}
    multiline
    placeholder="Markdown"
    saveLabel={dialog.id ? 'Save' : 'Add'}
    allowEmpty={dialog.id !== null}
    testid="canvas-text-dialog"
    {onDraft}
    onSave={saveText}
    onCancel={closeDialog}
  />
{:else if dialog?.kind === 'link'}
  <CanvasTextDialog
    title="Add link"
    label="Web address"
    value={dialog.value}
    placeholder="https://example.org"
    saveLabel="Add"
    allowEmpty={false}
    error={dialog.error}
    testid="canvas-link-dialog"
    {onDraft}
    onSave={saveLink}
    onCancel={closeDialog}
  />
{:else if dialog?.kind === 'label'}
  <CanvasTextDialog
    title="Edge label"
    description="A known prefixed name such as schema:author also links the two objects in the graph."
    label="Label of the edge"
    value={dialog.value}
    placeholder="Label"
    testid="canvas-label-dialog"
    {onDraft}
    onSave={saveLabel}
    onCancel={closeDialog}
  />
{:else if dialog?.kind === 'object'}
  <ObjectPickerDialog exclude={uuid} onPick={pickObject} onCancel={closeDialog} />
{/if}

<style>
  .canvas-editor {
    /* The JSON Canvas presets "1"–"6": red, orange, yellow, green, cyan, purple. */
    --canvas-color-1: #ef4444;
    --canvas-color-2: #f97316;
    --canvas-color-3: #eab308;
    --canvas-color-4: #22c55e;
    --canvas-color-5: #06b6d4;
    --canvas-color-6: #a855f7;
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--editor-bg);
    color: var(--fg);
  }

  :global(.dark) .canvas-editor {
    --canvas-color-1: #f87171;
    --canvas-color-2: #fb923c;
    --canvas-color-3: #facc15;
    --canvas-color-4: #4ade80;
    --canvas-color-5: #22d3ee;
    --canvas-color-6: #c084fc;
  }

  .toolbar {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 0.15rem;
    padding: 0.25rem 0.75rem;
    overflow-x: auto;
    border-bottom: 1px solid var(--border);
    scrollbar-width: none;
  }

  .narrow .toolbar {
    padding: 0.25rem 0.5rem;
  }

  .sep {
    flex-shrink: 0;
    width: 1px;
    height: 1.25rem;
    margin: 0 0.3rem;
    background: var(--border);
  }

  .message {
    flex-shrink: 0;
    margin: 0;
    padding: 0.35rem 1rem;
    border-bottom: 1px solid var(--border);
    background: var(--accent);
    color: var(--fg);
    font-size: 0.85rem;
  }

  /* In view mode handles and resize frames stay out of the way. */
  .canvas-editor:not(.editing) :global(.canvas-handle.svelte-flow__handle) {
    opacity: 0 !important;
    pointer-events: none;
  }

  .board {
    position: relative;
    flex: 1;
    min-height: 0;
    /* Pinch on a card must not magnify the WebView; Svelte Flow owns touch. */
    touch-action: none;
  }

  .load-error,
  .empty {
    padding: 1rem 1.25rem;
    color: var(--muted-foreground);
  }

  .empty {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    margin: 0;
    text-align: center;
    pointer-events: none;
  }

  /* Svelte Flow in the app's colours. */
  .board :global(.canvas-flow) {
    --xy-background-color: var(--editor-bg);
    --xy-background-pattern-dots-color: var(--border);
    --xy-edge-stroke: var(--muted-foreground);
    --xy-edge-stroke-selected: var(--primary);
    --xy-connectionline-stroke: var(--primary);
    --xy-selection-background-color: color-mix(in srgb, var(--primary) 8%, transparent);
    --xy-selection-border: 1px dotted var(--primary);
    --xy-attribution-background-color: transparent;
    color: var(--fg);
  }

  /* Cards draw their own frame (CardFrame); the built-in group style is not wanted. */
  .board :global(.canvas-flow .svelte-flow__node-group),
  .board :global(.canvas-flow .svelte-flow__node-group.selectable.selected),
  .board :global(.canvas-flow .svelte-flow__node-group.selectable:hover),
  .board :global(.canvas-flow .svelte-flow__node-group.selectable:focus) {
    padding: 0;
    border: 0;
    border-radius: 0;
    background: none;
    box-shadow: none;
    text-align: left;
    font-size: inherit;
    color: inherit;
  }

  .board :global(.canvas-flow .svelte-flow__edge-label) {
    background: transparent;
    padding: 0;
  }

  .board :global(.canvas-flow .svelte-flow__attribution a) {
    color: var(--muted-foreground);
  }
</style>
