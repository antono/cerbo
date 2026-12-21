<script lang="ts">
  import { onMount } from 'svelte';
  import { Pencil } from 'lucide-svelte';
  import { app, updatePageTitle, closeAllDialogs } from './stores.svelte';

  let { onClose }: { onClose: () => void } = $props();

  let title = $state(app.renameTitle);
  let renaming = $state(false);
  let error = $state('');
  let inputEl = $state<HTMLInputElement | null>(null);

  const currentUuid = app.renameUuid;
  const currentPage = $derived(app.pages.find(p => p.uuid === currentUuid));

  async function handleRename() {
    if (!title.trim() || renaming || !currentUuid) return;
    renaming = true;
    error = '';
    try {
      await updatePageTitle(currentUuid, title.trim());
      onClose();
    } catch (e) {
      error = String(e);
    } finally {
      renaming = false;
    }
  }

  onMount(() => {
    inputEl?.focus();
    // Select all text for easy replacement
    inputEl?.setSelectionRange(0, inputEl.value.length);

    function handleWindowKeydown(e: KeyboardEvent) {
      if (e.key === 'Escape') {
        e.preventDefault();
        onClose();
      } else if (e.key === 'Enter') {
        e.preventDefault();
        handleRename();
      }
    }

    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => window.removeEventListener('keydown', handleWindowKeydown, true);
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop" onclick={onClose} role="presentation">
  <div 
    class="dialog-modal" 
    onclick={(e) => e.stopPropagation()} 
    role="dialog" 
    aria-modal="true"
    tabindex="-1"
  >
    <div class="header">
      <Pencil size={18} class="icon" />
      <span class="title">Rename Page</span>
    </div>

    <div class="body">
      <div class="current-meta">
        <div class="meta-item">
          <span class="label">Current Title:</span>
          <span class="value">{currentPage?.title ?? '...'}</span>
        </div>
      </div>

      <div class="field">
        <label for="rename-title" class="field-label">New Title</label>
        <input
          id="rename-title"
          bind:this={inputEl}
          bind:value={title}
          placeholder="Enter new title..."
          class="dialog-input"
          spellcheck="false"
          autocomplete="off"
          disabled={renaming}
        />
      </div>

      {#if error}
        <div class="error-msg">{error}</div>
      {/if}
    </div>

    <div class="dialog-footer">
      <div class="shortcuts">
        <span><kbd>↵</kbd> to rename</span>
        <span><kbd>esc</kbd> to close</span>
      </div>
      {#if renaming}
        <div class="loading">Renaming...</div>
      {/if}
    </div>
  </div>
</div>

<style>
  .header .icon {
    color: var(--primary);
  }

  .current-meta {
    background: var(--accent-hover);
    padding: 0.75rem;
    border-radius: var(--radius);
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    font-size: 0.85rem;
  }

  .meta-item {
    display: flex;
    gap: 0.5rem;
  }

  .meta-item .label {
    color: var(--muted-foreground);
    width: 100px;
    flex-shrink: 0;
  }

  .meta-item .value {
    font-weight: 500;
  }

  .loading {
    font-size: 0.8rem;
    color: var(--primary);
    font-weight: 500;
  }
</style>
