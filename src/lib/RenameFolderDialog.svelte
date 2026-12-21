<script lang="ts">
  /** "Rename folder" (spec `desktop-page-tree`, "Folder actions"). */
  import { onMount } from 'svelte';
  import { FolderPen } from 'lucide-svelte';
  import { app, renameFolder } from './stores.svelte';
  import { virtualPathError } from './virtual-path';

  let { onClose }: { onClose: () => void } = $props();

  const path = app.renameFolderPath ?? '';
  const segments = path.split('/');
  const parent = segments.slice(0, -1).join('/');
  let name = $state(segments[segments.length - 1]);
  let renaming = $state(false);
  let error = $state('');
  let inputEl = $state<HTMLInputElement | null>(null);

  const target = $derived(parent ? `${parent}/${name.trim()}` : name.trim());
  const validation = $derived(name.trim() === '' ? 'name must not be empty' : virtualPathError(target));
  const unchanged = $derived(target === path);

  async function handleRename() {
    if (renaming || validation !== null) return;
    if (unchanged) {
      onClose();
      return;
    }
    renaming = true;
    error = '';
    try {
      await renameFolder(path, target);
      onClose();
    } catch (e) {
      error = String(e);
    } finally {
      renaming = false;
    }
  }

  onMount(() => {
    inputEl?.focus();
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
  <div class="dialog-modal" onclick={(e) => e.stopPropagation()} role="dialog" aria-modal="true" tabindex="-1">
    <div class="header">
      <FolderPen size={18} class="icon" />
      <span class="title">Rename Folder</span>
    </div>

    <div class="body">
      <div class="current-meta">
        <div class="meta-item">
          <span class="label">Folder:</span>
          <span class="value">{path}</span>
        </div>
      </div>

      <div class="field">
        <label for="rename-folder" class="field-label">New name</label>
        <div class="name-row">
          {#if parent}<span class="parent">{parent}/</span>{/if}
          <input
            id="rename-folder"
            bind:this={inputEl}
            bind:value={name}
            placeholder="folder name"
            class="dialog-input"
            class:invalid={validation !== null}
            spellcheck="false"
            autocomplete="off"
            disabled={renaming}
          />
        </div>
        {#if validation}
          <div class="error-msg">{validation}</div>
        {:else if !unchanged}
          <div class="hint">Every page under <code>{path}</code> moves to <code>{target}</code>.</div>
        {/if}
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
      <button type="button" class="primary-btn" onclick={handleRename} disabled={renaming || validation !== null}>
        {renaming ? 'Renaming…' : 'Rename'}
      </button>
    </div>
  </div>
</div>

<style>
  .current-meta {
    background: var(--accent-hover);
    padding: 0.75rem;
    border-radius: var(--radius);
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
  .name-row {
    display: flex;
    align-items: center;
    gap: 0.25rem;
  }
  .parent {
    color: var(--muted-foreground);
    font-size: 0.95rem;
    white-space: nowrap;
  }
  .dialog-input {
    flex: 1;
    min-width: 0;
  }
  .dialog-input.invalid {
    border-color: #ef4444;
  }
  .hint code {
    font-family: ui-monospace, monospace;
  }
</style>
