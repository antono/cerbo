<script lang="ts">
  /**
   * The bar over a temporary object in the main area (spec
   * `temporary-objects`, "Marked as temporary"): it says that the object is
   * not in the vault and goes when Cerbo closes, and offers "Save to Vault"
   * and "Discard". Props only, so the catalog shows it too.
   */
  import { Hourglass } from 'lucide-svelte';
  import { TEMPORARY_TEXT, temporaryKind } from './temporary';

  let {
    objectType,
    saving = false,
    onSave,
    onDiscard,
  }: { objectType: string; saving?: boolean; onSave: () => void; onDiscard: () => void } = $props();
</script>

<div class="temporary-bar" role="status" data-testid="temporary-bar">
  <Hourglass size={16} class="icon" />
  <div class="text">
    <span class="title">{TEMPORARY_TEXT.bar(temporaryKind(objectType))}</span>
    <span class="note">{TEMPORARY_TEXT.barNote}</span>
  </div>
  <div class="actions">
    <button type="button" class="secondary-btn" data-testid="temporary-discard" disabled={saving} onclick={onDiscard}>
      {TEMPORARY_TEXT.discard}
    </button>
    <button type="button" class="primary-btn" data-testid="temporary-save" disabled={saving} onclick={onSave}>
      {saving ? TEMPORARY_TEXT.saving : TEMPORARY_TEXT.save}
    </button>
  </div>
</div>

<style>
  .temporary-bar {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.5rem 1rem;
    border-bottom: 1px solid var(--temporary-border);
    background: var(--temporary-bar-bg);
    font-size: 0.85rem;
    flex-shrink: 0;
  }
  .temporary-bar :global(.icon) {
    flex-shrink: 0;
    color: var(--temporary-fg);
  }
  .text {
    display: flex;
    flex-wrap: wrap;
    column-gap: 0.5rem;
    flex: 1;
    min-width: 0;
  }
  .title {
    font-weight: 600;
    color: var(--temporary-fg);
  }
  .note {
    color: var(--muted-foreground);
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    gap: 0.5rem;
    flex-shrink: 0;
  }
  /* A phone: the buttons go under the text, each wide enough for a finger. */
  @media (max-width: 520px) {
    .temporary-bar {
      flex-wrap: wrap;
    }
    .actions {
      width: 100%;
      justify-content: flex-end;
    }
  }
</style>
