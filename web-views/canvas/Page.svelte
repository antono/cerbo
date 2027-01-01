<script lang="ts">
  /** The canvas of `cerbo-gtk`: the web desktop's own viewer. */
  import CanvasViewer from '#lib/viewers/canvas/CanvasViewer.svelte';
  import { app } from '../host/stores.svelte';
</script>

{#if app.object}
  <CanvasViewer object={app.object} />
{/if}
