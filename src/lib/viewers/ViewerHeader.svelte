<script lang="ts">
  /**
   * The header every viewer shows: an icon, the object's title and, for an
   * attachment, a button that opens its file in the system's default
   * application (what opening an attachment did before it had a viewer).
   */
  import type { Snippet } from 'svelte';
  import type { ActionIcon } from '../actions';
  import { invoke } from '@tauri-apps/api/core';
  import { ExternalLink } from 'lucide-svelte';
  import { setError } from '../stores.svelte';
  import type { ViewedObject } from './registry';

  let {
    object,
    title = object.title,
    icon: Icon,
    children,
  }: { object: ViewedObject; title?: string; icon: ActionIcon; children?: Snippet } = $props();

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
  <h1>{title}</h1>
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
