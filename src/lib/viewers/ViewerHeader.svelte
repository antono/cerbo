<script lang="ts">
  /**
   * The header every viewer shows: an icon, the object's title and, for an
   * attachment, a button that opens its file in the system's default
   * application (what opening an attachment did before it had a viewer).
   */
  import { untrack, type Snippet } from 'svelte';
  import type { ActionIcon } from '../actions';
  import { invoke } from '@tauri-apps/api/core';
  import { ExternalLink } from 'lucide-svelte';
  import { app, renameObject, setError } from '../stores.svelte';
  import type { ViewedObject } from './registry';

  let {
    object,
    title = object.title,
    icon: Icon,
    children,
  }: { object: ViewedObject; title?: string; icon: ActionIcon; children?: Snippet } = $props();

  // The title is edited in place: a click on it, or at once for an object
  // just made (`app.editTitleUuid`, spec `object-creation`, "Created without
  // a dialog"). `renamed` shows the new title until the props catch up.
  let editing = $state(false);
  let draft = $state('');
  let renamed = $state<string | null>(null);
  let shown = $derived(renamed ?? title);

  // Only a different object resets the title: the same one comes back as a
  // new value after every reload of the vault's objects.
  const uuid = $derived(object.uuid);
  $effect(() => {
    void uuid;
    untrack(() => {
      renamed = null;
      editing = false;
    });
  });
  $effect(() => {
    if (app.editTitleUuid !== uuid) return;
    untrack(() => {
      app.editTitleUuid = null;
      startEditing();
    });
  });

  function startEditing() {
    draft = shown;
    editing = true;
  }

  function focusSelected(node: HTMLInputElement) {
    node.focus();
    node.select();
  }

  async function save() {
    if (!editing) return;
    editing = false;
    const next = draft.trim();
    if (!next || next === shown) return;
    try {
      await renameObject(object.uuid, next);
      renamed = next;
    } catch (e) {
      setError(String(e));
    }
  }

  function onTitleKey(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      void save();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      editing = false;
    }
  }

  async function openExternally() {
    try {
      await invoke('attachment_open', { uuid: object.uuid });
    } catch (e) {
      setError(String(e));
    }
  }
</script>

<header class="viewer-header">
  <Icon size={18} />
  {#if editing}
    <input
      class="title-input"
      data-testid="viewer-title-input"
      aria-label="Title"
      bind:value={draft}
      use:focusSelected
      onkeydown={onTitleKey}
      onblur={() => void save()}
    />
  {:else}
    <h1>
      <button class="title" data-testid="viewer-title" title="Rename" onclick={startEditing}>{shown}</button>
    </h1>
  {/if}
  <div class="actions">
    {@render children?.()}
    {#if object.objectType === 'Attachment' && object.file}
      <button
        class="action"
        data-testid="viewer-open-externally"
        title="Open in the default application"
        aria-label="Open in the default application"
        onclick={openExternally}
      >
        <ExternalLink size={16} />
      </button>
    {/if}
  </div>
</header>

<style>
  .viewer-header {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 1rem 1.25rem 0.5rem;
    flex-shrink: 0;
  }

  h1 {
    margin: 0;
    font-size: 1.25rem;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }

  .title {
    max-width: 100%;
    padding: 0;
    border: none;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: text;
  }

  .title-input {
    flex: 1;
    min-width: 0;
    padding: 0.125rem 0.375rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--editor-bg);
    color: var(--fg);
    font: inherit;
    font-size: 1.25rem;
    font-weight: 600;
  }

  .actions {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 0.25rem;
  }

  .actions :global(.action) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.25rem;
    min-width: 32px;
    height: 32px;
    padding: 0 0.5rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
    font-size: 0.8rem;
    cursor: pointer;
  }

  .actions :global(.action:hover),
  .actions :global(.action:focus-visible) {
    background: var(--accent-hover);
    outline: none;
  }

  .actions :global(.action:disabled) {
    opacity: 0.5;
    cursor: default;
  }
</style>
