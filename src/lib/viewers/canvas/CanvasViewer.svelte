<script lang="ts">
  /**
   * Viewer and editor of a `Canvas` object (spec `canvas-editor`): the board
   * of `canvas.json` on Svelte Flow, loaded with this plugin only, so the
   * library costs nothing until a canvas opens (design D6). Another canvas
   * gets a fresh editor, with its own board, view and pending save.
   */
  import { SvelteFlowProvider } from '@xyflow/svelte';
  import type { ViewerProps } from '../registry';
  import CanvasEditor from './CanvasEditor.svelte';

  let { object }: ViewerProps = $props();
</script>

{#key object.uuid}
  <SvelteFlowProvider>
    <CanvasEditor {object} />
  </SvelteFlowProvider>
{/key}
