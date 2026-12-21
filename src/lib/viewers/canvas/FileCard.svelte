<script lang="ts">
  /**
   * An object card (`file` card): the object's icon and title, which opens
   * it, and for a note the start of its text (spec `canvas-editor`, "Card
   * content"). A card naming an object the vault does not have, or a path
   * that is not a `cerbo:` link, says so.
   */
  import { invoke } from '@tauri-apps/api/core';
  import { CircleAlert } from 'lucide-svelte';
  import type { NodeProps } from '@xyflow/svelte';
  import { app } from '../../stores.svelte';
  import { rowIcon, rowTypeLabel } from '../../object-icons';
  import CardFrame from './CardFrame.svelte';
  import { excerpt, fileUuid } from './cards';
  import { canvasEditor } from './context';
  import type { FlowNode } from './flow';

  let { id, data, selected }: NodeProps<FlowNode> = $props();

  const editor = canvasEditor();
  const file = $derived(typeof data.card.file === 'string' ? data.card.file : '');
  const uuid = $derived(fileUuid(file, app.activeVaultId));
  const object = $derived(uuid ? app.vaultObjects.find((o) => o.uuid === uuid) : undefined);
  const page = $derived(uuid ? app.pages.find((p) => p.uuid === uuid) : undefined);
  const title = $derived(object?.title ?? page?.title ?? '');
  const Icon = $derived(rowIcon({ uuid: uuid ?? '', title, objectType: object?.objectType, file: object?.file }));
  const typeLabel = $derived(rowTypeLabel({ uuid: uuid ?? '', title, objectType: object?.objectType, file: object?.file }));

  /** The start of the note's text, read once per note. */
  let text = $state<string | null>(null);
  $effect(() => {
    const target = page ? uuid : null;
    const name = title;
    text = null;
    if (!target) return;
    let live = true;
    invoke<string>('page_read', { uuid: target })
      .then((content) => {
        if (live) text = excerpt(content, name);
      })
      .catch(() => {
        if (live) text = null;
      });
    return () => {
      live = false;
    };
  });
</script>

<CardFrame {id} type="file" {selected} color={data.card.color}>
  <div class="file-card" data-testid="canvas-file-card" data-uuid={uuid}>
    {#if uuid && (object || page)}
      <button
        type="button"
        class="title nodrag"
        data-testid="canvas-file-title"
        title="Open {title}"
        onclick={() => editor.openObject(uuid)}
      >
        <Icon size={15} aria-label={typeLabel} />
        <span class="name">{title || 'Untitled'}</span>
      </button>
      {#if text}
        <p class="excerpt" data-testid="canvas-file-excerpt">{text}</p>
      {/if}
    {:else}
      <p class="missing" data-testid="canvas-file-missing">
        <CircleAlert size={15} aria-hidden="true" />
        <span>
          {#if uuid}
            This object is missing from the vault.
          {:else}
            Not an object of this vault: <code>{file || '(empty)'}</code>
          {/if}
        </span>
      </p>
    {/if}
  </div>
</CardFrame>

<style>
  .file-card {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    height: 100%;
    padding: 0.5rem 0.75rem;
    overflow: hidden;
  }

  .title {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
    min-height: 28px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--primary);
    font: inherit;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }

  .title:hover .name,
  .title:focus-visible .name {
    text-decoration: underline;
  }

  .title :global(svg) {
    flex-shrink: 0;
    color: var(--muted-foreground);
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .excerpt {
    margin: 0;
    overflow: hidden;
    color: var(--muted-foreground);
    font-size: 0.85rem;
    line-height: 1.45;
  }

  .missing {
    display: flex;
    gap: 0.4rem;
    margin: 0;
    color: var(--muted-foreground);
    font-size: 0.85rem;
    overflow-wrap: anywhere;
  }

  .missing :global(svg) {
    flex-shrink: 0;
    margin-top: 0.15rem;
    color: var(--color-destructive);
  }
</style>
