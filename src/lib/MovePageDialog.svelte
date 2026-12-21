<script lang="ts">
  /** "Move to…" (spec `desktop-page-tree`, "Move page dialog"). */
  import { onMount } from 'svelte';
  import { FolderInput } from 'lucide-svelte';
  import { app, movePage, treeEntries } from './stores.svelte';
  import VirtualPathInput from './VirtualPathInput.svelte';
  import { normalizeVirtualPath, virtualPathError } from './virtual-path';

  let { onClose }: { onClose: () => void } = $props();

  const uuid = app.moveUuid;
  // Any object of the tree, not only a page (spec `object-tree`).
  const page = $derived(treeEntries().find((p) => p.uuid === uuid));
  let value = $state(treeEntries().find((p) => p.uuid === uuid)?.virtualPath ?? '');
  let suggestionsOpen = $state(false);
  let suggestionActive = $state(false);
  let inputEl = $state<HTMLInputElement | null>(null);
  let moving = $state(false);
  let error = $state('');

  const invalid = $derived(virtualPathError(value.trim()) !== null);
  const unchanged = $derived(normalizeVirtualPath(value) === (page?.virtualPath ?? null));

  async function handleMove() {
    if (!uuid || moving || invalid) return;
    if (unchanged) {
      onClose();
      return;
    }
    moving = true;
    error = '';
    try {
      await movePage(uuid, normalizeVirtualPath(value));
      onClose();
    } catch (e) {
      error = String(e);
    } finally {
      moving = false;
    }
  }

  onMount(() => {
    inputEl?.focus();
    inputEl?.setSelectionRange(0, inputEl.value.length);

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
        handleMove();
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
      <FolderInput size={18} class="icon" />
      <span class="title">Move Page</span>
    </div>

    <div class="body">
      <div class="current-meta">
        <div class="meta-item">
          <span class="label">Page:</span>
          <span class="value">{page?.title ?? '…'}</span>
        </div>
        <div class="meta-item">
          <span class="label">Now in:</span>
          <span class="value">{page?.virtualPath ?? '(root)'}</span>
        </div>
      </div>

      <div class="field">
        <label for="move-path" class="field-label">Move to <span class="optional">(empty = root)</span></label>
        <VirtualPathInput id="move-path" bind:value bind:suggestionsOpen bind:suggestionActive bind:inputEl disabled={moving} />
      </div>

      {#if error}
        <div class="error-msg">{error}</div>
      {/if}
    </div>

    <div class="dialog-footer">
      <div class="shortcuts">
        <span><kbd>↵</kbd> to move</span>
        <span><kbd>esc</kbd> to close</span>
      </div>
      <button type="button" class="primary-btn" onclick={handleMove} disabled={moving || invalid}>
        {moving ? 'Moving…' : 'Move'}
      </button>
    </div>
  </div>
</div>

<style>
  /* The path suggestions may open past the dialog's edge. */
  .dialog-modal {
    overflow: visible;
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
    word-break: break-all;
  }
  .optional {
    font-weight: 400;
    text-transform: none;
  }
</style>
