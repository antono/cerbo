<script lang="ts">
  /**
   * Shows object `uuid` with viewer plugin `viewer` (see `registry.ts`):
   * loads the plugin's component on first use and hands it the object.
   */
  import { app } from '../stores.svelte';
  import { viewerById, type ViewedObject } from './registry';

  let { uuid, viewer }: { uuid: string; viewer: string } = $props();

  let plugin = $derived(viewerById(viewer));
  let object = $derived<ViewedObject>(
    app.vaultObjects.find((o) => o.uuid === uuid) ?? { uuid, title: '', objectType: '' },
  );
  let loading = $derived(plugin?.load());
</script>

{#if !plugin || !loading}
  <p class="message" role="alert">No viewer “{viewer}” is installed.</p>
{:else}
  {#await loading}
    <p class="message">Loading…</p>
  {:then mod}
    {#key uuid}
      <mod.default {object} />
    {/key}
  {:catch e}
    <p class="message" role="alert">The {plugin.label} viewer failed to load: {String(e)}</p>
  {/await}
{/if}

<style>
  .message {
    padding: 1rem 1.25rem;
    color: var(--muted-foreground);
  }
</style>
