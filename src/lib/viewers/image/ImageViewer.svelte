<script lang="ts">
  /**
   * An image attachment: fitted to the viewer at first; the button switches
   * to its own size and back. A click on the picture, or the fullscreen
   * button, opens it in the fullscreen viewer (spec `visual-zoom`). Read
   * through the asset protocol, like images in pages.
   */
  import { convertFileSrc } from '@tauri-apps/api/core';
  import { Image as ImageIcon, Maximize2 } from 'lucide-svelte';
  import { openZoom } from '../../zoom/zoom-store.svelte';
  import type { ViewerProps } from '../registry';
  import ViewerHeader from '../ViewerHeader.svelte';
  import { missingFileText } from '../registry';

  let { object }: ViewerProps = $props();

  let fit = $state(true);
  let failed = $state(false);
  let size = $state<{ w: number; h: number } | null>(null);

  let src = $derived(object.file ? convertFileSrc(object.file) : null);

  function loaded(e: Event) {
    const img = e.currentTarget as HTMLImageElement;
    size = { w: img.naturalWidth, h: img.naturalHeight };
    failed = false;
  }

  function fullscreen() {
    if (src) openZoom({ kind: 'image', src, alt: object.title });
  }
</script>

<div class="image-viewer" data-testid="image-viewer">
  <ViewerHeader {object} icon={ImageIcon}>
    {#if size}
      <span class="size" data-testid="image-size">{size.w} × {size.h}</span>
    {/if}
    {#if src && !failed}
      <button class="action" data-testid="image-fit" aria-pressed={fit} onclick={() => (fit = !fit)}>
        {fit ? '100%' : 'Fit'}
      </button>
      <button class="action" data-testid="image-fullscreen" title="Fullscreen" aria-label="Fullscreen" onclick={fullscreen}>
        <Maximize2 size={14} />
      </button>
    {/if}
  </ViewerHeader>

  {#if !src}
    <p class="message" role="alert">{missingFileText(object)}</p>
  {:else if failed}
    <p class="message" role="alert">This image cannot be shown.</p>
  {:else}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
    <div class="stage" class:fit>
      <img
        {src}
        alt={object.title}
        data-testid="image-viewer-img"
        onload={loaded}
        onerror={() => (failed = true)}
        onclick={fullscreen}
      />
    </div>
  {/if}
</div>

<style>
  .image-viewer {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--editor-bg);
    color: var(--fg);
  }

  .size {
    font-size: 0.8rem;
    color: var(--muted-foreground);
    margin-right: 0.25rem;
  }

  .stage {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 1.25rem 1.25rem;
  }

  .stage.fit {
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }

  .stage.fit img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }

  img {
    cursor: zoom-in;
  }

  /* Transparent images show on a checkerboard, so their edges are visible. */
  img {
    background: repeating-conic-gradient(var(--accent) 0% 25%, transparent 0% 50%) 50% / 16px 16px;
  }

  .message {
    padding: 1rem 1.25rem;
    color: var(--muted-foreground);
  }
</style>
