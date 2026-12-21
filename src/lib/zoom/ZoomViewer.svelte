<script lang="ts">
  /**
   * The fullscreen viewer for pictures and diagrams (spec `visual-zoom`).
   * Mounted once in the root layout; shows `zoom.content` when set.
   *
   * Zoom resizes the content box instead of scaling it with a transform, so a
   * diagram's SVG redraws sharp at every size (design: "Zoom by size").
   */
  import { onMount, tick } from 'svelte';
  import { Maximize, Minus, Plus, X } from 'lucide-svelte';
  import { closeZoom, zoom } from './zoom-store.svelte';
  import { STEP, centred, fit, percent, wheelFactor, zoomAt, type Size, type View } from './zoom-math';

  let stageEl = $state<HTMLDivElement>();
  let natural = $state<Size | null>(null);
  let view = $state<View>({ scale: 1, x: 0, y: 0 });
  let failed = $state(false);

  let content = $derived(zoom.content);

  /** The SVG markup sized to fill its box. */
  let svgMarkup = $derived.by(() => {
    if (content?.kind !== 'svg') return '';
    const doc = new DOMParser().parseFromString(content.markup, 'image/svg+xml');
    const svg = doc.documentElement;
    svg.setAttribute('width', '100%');
    svg.setAttribute('height', '100%');
    svg.removeAttribute('style');
    svg.removeAttribute('id');
    return new XMLSerializer().serializeToString(svg);
  });

  function stageSize(): Size {
    const r = stageEl?.getBoundingClientRect();
    return { w: r?.width ?? window.innerWidth, h: r?.height ?? window.innerHeight };
  }

  function fitNow() {
    if (natural) view = fit(natural, stageSize());
  }

  function actualSize() {
    if (natural) view = centred(natural, stageSize(), 1);
  }

  function zoomBy(factor: number, at?: { x: number; y: number }) {
    const s = stageSize();
    view = zoomAt(view, factor, at ?? { x: s.w / 2, y: s.h / 2 });
  }

  // A new content: take its size and fit it.
  $effect(() => {
    const c = content;
    failed = false;
    natural = c?.kind === 'svg' ? { w: c.w, h: c.h } : null;
    if (c?.kind === 'svg') void tick().then(fitNow);
  });

  function imageLoaded(e: Event) {
    const img = e.currentTarget as HTMLImageElement;
    natural = { w: img.naturalWidth || 1, h: img.naturalHeight || 1 };
    fitNow();
  }

  // ── Pointer: one finger or the mouse pans, two fingers pinch ──────────
  const pointers = new Map<number, { x: number; y: number }>();
  let pinch: { dist: number; mid: { x: number; y: number } } | null = null;
  let moved = false;
  /** Pointer capture retargets the click; remember where the press began. */
  let downOnBackdrop = false;

  function local(e: PointerEvent) {
    const r = stageEl!.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }

  function pinchState() {
    const [a, b] = [...pointers.values()];
    return { dist: Math.hypot(a.x - b.x, a.y - b.y) || 1, mid: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 } };
  }

  function pointerDown(e: PointerEvent) {
    if (e.button !== 0) return;
    pointers.set(e.pointerId, local(e));
    moved = false;
    downOnBackdrop = pointers.size === 1 && e.target === stageEl;
    stageEl?.setPointerCapture(e.pointerId);
    if (pointers.size === 2) pinch = pinchState();
  }

  function pointerMove(e: PointerEvent) {
    const prev = pointers.get(e.pointerId);
    if (!prev) return;
    const now = local(e);
    pointers.set(e.pointerId, now);
    if (pointers.size >= 2 && pinch) {
      const next = pinchState();
      const zoomed = zoomAt(view, next.dist / pinch.dist, pinch.mid);
      view = { ...zoomed, x: zoomed.x + next.mid.x - pinch.mid.x, y: zoomed.y + next.mid.y - pinch.mid.y };
      pinch = next;
      moved = true;
      return;
    }
    const dx = now.x - prev.x;
    const dy = now.y - prev.y;
    if (Math.abs(dx) + Math.abs(dy) > 0) {
      moved = moved || Math.abs(dx) + Math.abs(dy) > 2;
      view = { ...view, x: view.x + dx, y: view.y + dy };
    }
  }

  function pointerUp(e: PointerEvent) {
    pointers.delete(e.pointerId);
    pinch = pointers.size >= 2 ? pinchState() : null;
  }

  /** A click (not a drag) on the empty backdrop closes the viewer. */
  function stageClick() {
    if (moved || !downOnBackdrop) return;
    closeZoom();
  }

  function wheel(e: WheelEvent) {
    e.preventDefault();
    const r = stageEl!.getBoundingClientRect();
    zoomBy(wheelFactor(e.deltaY, e.deltaMode), { x: e.clientX - r.left, y: e.clientY - r.top });
  }

  function dblclick(e: MouseEvent) {
    if (!natural) return;
    const r = stageEl!.getBoundingClientRect();
    const fitted = fit(natural, stageSize());
    // From fitted: zoom twice toward the point; otherwise back to fitted.
    if (Math.abs(view.scale - fitted.scale) < 0.01) zoomBy(2, { x: e.clientX - r.left, y: e.clientY - r.top });
    else view = fitted;
  }

  onMount(() => {
    function keydown(e: KeyboardEvent) {
      if (!zoom.content) return;
      // While open, no other hotkey of the app runs.
      e.stopPropagation();
      if (e.ctrlKey || e.metaKey || e.altKey) {
        e.preventDefault();
        return;
      }
      if (e.key === 'Escape') closeZoom();
      else if (e.key === '+' || e.key === '=') zoomBy(STEP);
      else if (e.key === '-' || e.key === '_') zoomBy(1 / STEP);
      else if (e.key === '0') fitNow();
      else if (e.key === '1') actualSize();
      else return;
      e.preventDefault();
    }
    function resized() {
      if (zoom.content) fitNow();
    }
    window.addEventListener('keydown', keydown, true);
    window.addEventListener('resize', resized);
    return () => {
      window.removeEventListener('keydown', keydown, true);
      window.removeEventListener('resize', resized);
    };
  });

  // The wheel listener must not be passive, or the page scrolls instead.
  $effect(() => {
    const el = stageEl;
    if (!el) return;
    el.addEventListener('wheel', wheel, { passive: false });
    return () => el.removeEventListener('wheel', wheel);
  });
</script>

{#if content}
  <div class="zoom-viewer" role="dialog" aria-modal="true" aria-label={content.alt || 'Picture'} data-testid="zoom-viewer" data-scale={view.scale}>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div
      class="stage"
      bind:this={stageEl}
      onpointerdown={pointerDown}
      onpointermove={pointerMove}
      onpointerup={pointerUp}
      onpointercancel={pointerUp}
      onclick={stageClick}
      ondblclick={dblclick}
      data-testid="zoom-stage"
    >
      {#if failed}
        <p class="message" role="alert">This picture cannot be shown.</p>
      {:else}
        <div
          class="content"
          class:hidden={!natural}
          style:width="{(natural?.w ?? 0) * view.scale}px"
          style:height="{(natural?.h ?? 0) * view.scale}px"
          style:transform="translate({view.x}px, {view.y}px)"
          data-testid="zoom-content"
        >
          {#if content.kind === 'image'}
            <img src={content.src} alt={content.alt} draggable="false" onload={imageLoaded} onerror={() => (failed = true)} />
          {:else}
            <!-- The markup is mermaid's own output (securityLevel strict), shown again. -->
            {@html svgMarkup}
          {/if}
        </div>
      {/if}
    </div>

    <div class="controls" role="toolbar" aria-label="Zoom">
      <button type="button" onclick={() => zoomBy(1 / STEP)} title="Zoom out (−)" aria-label="Zoom out" data-testid="zoom-out"><Minus size={16} /></button>
      <span class="percent" data-testid="zoom-percent">{percent(view.scale)}</span>
      <button type="button" onclick={() => zoomBy(STEP)} title="Zoom in (+)" aria-label="Zoom in" data-testid="zoom-in"><Plus size={16} /></button>
      <button type="button" onclick={fitNow} title="Fit to screen (0)" aria-label="Fit to screen" data-testid="zoom-fit"><Maximize size={16} /></button>
      <button type="button" class="text" onclick={actualSize} title="Actual size (1)" data-testid="zoom-actual">100%</button>
      <span class="sep"></span>
      <button type="button" onclick={closeZoom} title="Close (Esc)" aria-label="Close" data-testid="zoom-close"><X size={16} /></button>
    </div>
  </div>
{/if}

<style>
  .zoom-viewer {
    position: fixed;
    inset: 0;
    z-index: 2000;
    background: color-mix(in srgb, var(--bg) 94%, transparent);
    backdrop-filter: blur(2px);
  }

  .stage {
    position: absolute;
    inset: 0;
    overflow: hidden;
    touch-action: none;
    cursor: grab;
    user-select: none;
  }

  .stage:active {
    cursor: grabbing;
  }

  .content {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
  }

  .content.hidden {
    visibility: hidden;
  }

  .content img,
  .content :global(svg) {
    display: block;
    width: 100%;
    height: 100%;
    max-width: none;
  }

  .message {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--muted-foreground);
  }

  .controls {
    position: absolute;
    left: 50%;
    bottom: max(16px, env(safe-area-inset-bottom));
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 4px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--bg);
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.15);
  }

  .controls button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 36px;
    height: 36px;
    padding: 0 8px;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: var(--fg);
    font-size: 13px;
    cursor: pointer;
  }

  .controls button:hover {
    background: var(--accent-hover);
  }

  .percent {
    min-width: 52px;
    text-align: center;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    color: var(--muted-foreground);
  }

  .sep {
    width: 1px;
    height: 20px;
    margin: 0 4px;
    background: var(--border);
  }
</style>
