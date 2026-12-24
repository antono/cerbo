<script lang="ts">
  /**
   * The quit prompt's list of temporary objects that were not saved (spec
   * `application-lifecycle`, "Quit lists unsaved temporary objects"): title,
   * type and, for another vault, its name, with "Save to Vault" beside each.
   * A saved row says so and has no button. Props only, for the catalog.
   */
  import { Check } from 'lucide-svelte';
  import { rowIcon } from './object-icons';
  import { TEMPORARY_TEXT, temporaryKind, unsavedCount, type UnsavedTemporary } from './temporary';

  let {
    objects,
    savingUuid = null,
    onSave,
  }: { objects: readonly UnsavedTemporary[]; savingUuid?: string | null; onSave: (row: UnsavedTemporary) => void } = $props();

  const left = $derived(unsavedCount(objects));
</script>

<div class="quit-temporary" data-testid="quit-temporary">
  {#if left > 0}
    <p class="note" data-testid="quit-temporary-note">{TEMPORARY_TEXT.quitNote(left)}</p>
  {/if}
  <ul class="rows">
    {#each objects as object (object.uuid)}
      {@const Icon = rowIcon(object)}
      <li class="row" class:saved={object.saved} data-testid="quit-temporary-row" data-uuid={object.uuid} data-saved={object.saved}>
        <Icon size={16} class="icon" />
        <div class="text">
          <span class="title">{object.title}</span>
          <span class="kind">
            {temporaryKind(object.objectType)}{#if object.vaultName}&nbsp;· {object.vaultName}{/if}
          </span>
          {#if object.error}
            <span class="error" role="alert">{object.error}</span>
          {/if}
        </div>
        {#if object.saved}
          <span class="done" data-testid="quit-temporary-saved"><Check size={14} /> {TEMPORARY_TEXT.saved}</span>
        {:else}
          <button
            type="button"
            class="secondary-btn"
            data-testid="quit-temporary-save"
            disabled={savingUuid !== null}
            onclick={() => onSave(object)}
          >
            {savingUuid === object.uuid ? TEMPORARY_TEXT.saving : TEMPORARY_TEXT.save}
          </button>
        {/if}
      </li>
    {/each}
  </ul>
</div>

<style>
  .quit-temporary {
    border: 1px solid var(--temporary-border);
    border-radius: var(--radius, 8px);
    background: var(--temporary-bg);
    padding: 0.5rem 0.75rem;
    font-size: 0.85rem;
  }
  .note {
    margin: 0 0 0.375rem;
    color: var(--temporary-fg);
    font-weight: 600;
  }
  /* A long list scrolls here, so Cancel and Quit stay in reach. */
  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: min(40vh, 16rem);
    overflow-y: auto;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.3rem 0;
  }
  .row + .row {
    border-top: 1px solid var(--temporary-border);
  }
  .row :global(.icon) {
    flex-shrink: 0;
    color: var(--muted-foreground);
  }
  .text {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
  }
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .kind {
    color: var(--muted-foreground);
    font-size: 0.75rem;
  }
  .error {
    color: var(--danger);
    font-size: 0.75rem;
    overflow-wrap: anywhere;
  }
  .done {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    flex-shrink: 0;
    color: var(--muted-foreground);
  }
  .row button {
    flex-shrink: 0;
  }
</style>
