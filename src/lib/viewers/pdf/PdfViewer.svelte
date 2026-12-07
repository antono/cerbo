<script lang="ts">
  /**
   * A PDF attachment drawn with pdf.js: every page on its own canvas, drawn
   * when it scrolls into view, fitted to the viewer's width and zoomable.
   * The bytes come from `attachment_bytes` (scripts may not fetch local files).
   */
  import { onDestroy } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { FileText, ZoomIn, ZoomOut } from 'lucide-svelte';
  import * as pdfjs from 'pdfjs-dist';
  import workerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
  import type { PDFDocumentLoadingTask, PDFDocumentProxy, RenderTask } from 'pdfjs-dist';
  import { missingFileText, type ViewerProps } from '../registry';
  import ViewerHeader from '../ViewerHeader.svelte';
  import { fitScale, stepZoom, ZOOM_STEPS } from './zoom';

  pdfjs.GlobalWorkerOptions.workerSrc = workerUrl;

  /** Room left beside a page, so a fitted page does not touch the edges. */
  const GUTTER = 40;

  let { object }: ViewerProps = $props();

  let doc = $state.raw<PDFDocumentProxy | null>(null);
  /** Width of page 1 in PDF points, for the fitted scale and placeholders. */
  let firstPage = $state<{ w: number; h: number } | null>(null);
  let error = $state<string | null>(null);
  let zoom = $state(1);
  let width = $state(0);

  let scale = $derived(firstPage ? fitScale(width - GUTTER, firstPage.w, zoom) : 1);
  let pages = $derived(doc ? Array.from({ length: doc.numPages }, (_, i) => i + 1) : []);

  /** The open document's loading task: destroying it frees the worker. */
  let loading: PDFDocumentLoadingTask | null = null;
  $effect(() => {
    const { uuid, file } = object;
    doc = null;
    firstPage = null;
    error = null;
    zoom = 1;
    if (!file) return;
    let stale = false;
    (async () => {
      try {
        const bytes = await invoke<ArrayBuffer>('attachment_bytes', { uuid });
        if (stale) return;
        const task = pdfjs.getDocument({ data: new Uint8Array(bytes) });
        loading = task;
        const pdf = await task.promise;
        const p1 = (await pdf.getPage(1)).getViewport({ scale: 1 });
        if (stale) return;
        firstPage = { w: p1.width, h: p1.height };
        doc = pdf;
      } catch (e) {
        if (!stale) error = e instanceof Error ? e.message : String(e);
      }
    })();
    return () => {
      stale = true;
      void loading?.destroy();
      loading = null;
    };
  });

  onDestroy(() => void loading?.destroy());

  /**
   * Draw page `n` on the canvas once it is near the visible area, and again
   * whenever the scale changes while it is.
   */
  function pageCanvas(canvas: HTMLCanvasElement, args: { n: number; scale: number; pdf: PDFDocumentProxy }) {
    let current = args;
    let visible = false;
    let drawn = -1;
    let task: RenderTask | null = null;

    async function draw() {
      if (!visible || drawn === current.scale) return;
      const { n, scale: s, pdf } = current;
      drawn = s;
      task?.cancel();
      try {
        const page = await pdf.getPage(n);
        const viewport = page.getViewport({ scale: s * window.devicePixelRatio });
        canvas.width = Math.floor(viewport.width);
        canvas.height = Math.floor(viewport.height);
        canvas.style.width = `${Math.floor(viewport.width / window.devicePixelRatio)}px`;
        canvas.style.height = `${Math.floor(viewport.height / window.devicePixelRatio)}px`;
        task = page.render({ canvas, viewport });
        await task.promise;
        canvas.dataset.rendered = 'true';
      } catch (e) {
        // A newer draw cancelled this one.
        if ((e as Error)?.name !== 'RenderingCancelledException') console.error('pdf page', n, e);
      }
    }

    const observer = new IntersectionObserver(
      (entries) => {
        visible = entries.some((e) => e.isIntersecting);
        void draw();
      },
      { rootMargin: '600px 0px' },
    );
    observer.observe(canvas);

    return {
      update(next: typeof args) {
        current = next;
        void draw();
      },
      destroy() {
        observer.disconnect();
        task?.cancel();
      },
    };
  }
</script>

<div class="pdf-viewer" data-testid="pdf-viewer">
  <ViewerHeader {object} icon={FileText}>
    {#if doc}
      <span class="count" data-testid="pdf-page-count">{doc.numPages} {doc.numPages === 1 ? 'page' : 'pages'}</span>
      <button class="action" title="Zoom out" aria-label="Zoom out" disabled={zoom <= ZOOM_STEPS[0]} onclick={() => (zoom = stepZoom(zoom, -1))}>
        <ZoomOut size={16} />
      </button>
      <button class="action" title="Fit width" data-testid="pdf-zoom" onclick={() => (zoom = 1)}>{Math.round(zoom * 100)}%</button>
      <button class="action" title="Zoom in" aria-label="Zoom in" disabled={zoom >= ZOOM_STEPS[ZOOM_STEPS.length - 1]} onclick={() => (zoom = stepZoom(zoom, 1))}>
        <ZoomIn size={16} />
      </button>
    {/if}
  </ViewerHeader>

  <div class="pages" bind:clientWidth={width}>
    {#if !object.file}
      <p class="message" role="alert">{missingFileText(object)}</p>
    {:else if error}
      <p class="message" role="alert">This PDF cannot be shown: {error}</p>
    {:else if !doc || !firstPage}
      <p class="message">Loading…</p>
    {:else}
      {#each pages as n (n)}
        <canvas
          class="page"
          data-testid="pdf-page"
          data-page={n}
          style="width: {Math.floor(firstPage.w * scale)}px; height: {Math.floor(firstPage.h * scale)}px;"
          use:pageCanvas={{ n, scale, pdf: doc }}
        ></canvas>
      {/each}
    {/if}
  </div>
</div>

<style>
  .pdf-viewer {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--editor-bg);
    color: var(--fg);
  }

  .count {
    font-size: 0.8rem;
    color: var(--muted-foreground);
    margin-right: 0.25rem;
  }

  .pages {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 1rem;
    padding: 0.5rem 0 1.25rem;
    background: var(--sidebar-bg);
  }

  .page {
    flex-shrink: 0;
    background: #fff;
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.25);
  }

  .message {
    padding: 1rem 1.25rem;
    color: var(--muted-foreground);
  }
</style>
