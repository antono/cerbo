<script lang="ts">
  /** "New folder" (spec `desktop-tree-editing`, "New folder dialog"). */
  import { onMount } from 'svelte';
  import { FolderPlus } from 'lucide-svelte';
  import { app, createFolder } from './stores.svelte';
  import VirtualPathInput from './VirtualPathInput.svelte';
  import { normalizeVirtualPath, virtualPathError } from './virtual-path';

  let { onClose }: { onClose: () => void } = $props();

  let value = $state(app.newFolderPath);
  let suggestionsOpen = $state(false);
  let suggestionActive = $state(false);
  let inputEl = $state<HTMLInputElement | null>(null);
  let creating = $state(false);
  let error = $state('');

  const path = $derived(normalizeVirtualPath(value));
  const invalid = $derived(path === null || virtualPathError(value.trim()) !== null);

  async function handleCreate() {
    if (creating || invalid || path === null) return;
    creating = true;
    error = '';
    try {
      await createFolder(path);
      onClose();
    } catch (e) {
      error = String(e);
    } finally {
      creating = false;
    }
  }

  onMount(() => {
    inputEl?.focus();
    // Keep a prefilled "parent/" and put the caret after it.
    inputEl?.setSelectionRange(inputEl.value.length, inputEl.value.length);

    function handleWindowKeydown(e: KeyboardEvent) {
      if (e.key === 'Escape') {
        e.preventDefault();
        if (suggestionsOpen) {
          // Consumed here; the layout's Escape must not close the dialog.
          e.stopPropagation();
          suggestionsOpen = false;
        } else {
          onClose();
        }
      } else if (e.key === 'Enter' && !suggestionActive) {
        e.preventDefault();
        handleCreate();
      }
    }

    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => window.removeEventListener('keydown', handleWindowKeydown, true);
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop" onclick={onClose} role="presentation">
  <div class="dialog-modal" onclick={(e) => e.stopPropagation()} role="dialog" aria-modal="true" tabindex="-1">
    <div class="header">
      <FolderPlus size={18} class="icon" />
      <span class="title">New Folder</span>
    </div>

    <div class="body">
      <div class="field">
        <label for="new-folder-path" class="field-label">Folder path</label>
        <VirtualPathInput id="new-folder-path" bind:value bind:suggestionsOpen bind:suggestionActive bind:inputEl disabled={creating} />
        <div class="hint">The folder stays in the sidebar while empty, until you delete it.</div>
      </div>

      {#if error}
        <div class="error-msg">{error}</div>
      {/if}
    </div>

    <div class="dialog-footer">
      <div class="shortcuts">
        <span><kbd>↵</kbd> to create</span>
        <span><kbd>esc</kbd> to close</span>
      </div>
      <button type="button" class="primary-btn" onclick={handleCreate} disabled={creating || invalid}>
        {creating ? 'Creating…' : 'Create'}
      </button>
    </div>
  </div>
</div>

<style>
  /* The path suggestions may open past the dialog's edge. */
  .dialog-modal {
    overflow: visible;
  }
</style>
