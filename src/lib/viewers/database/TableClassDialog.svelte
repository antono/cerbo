<script lang="ts">
  /**
   * Set what each row of a table is (spec `database-editing`, "Column meaning
   * in the column dialog"): the table's class, chosen among the classes of the
   * vault's ontologies or typed as a prefixed name. Empty clears it.
   */
  import { onMount } from 'svelte';
  import { Tag } from 'lucide-svelte';
  import TermPicker from './TermPicker.svelte';
  import { loadVocabulary, type Vocabulary } from './vocabulary';

  let {
    table,
    current = '',
    warnings = [],
    onSave,
    onClose,
  }: {
    table: string;
    /** The class now, or ''. */
    current?: string;
    /** What does not resolve in the table's class (`warningsFor`). */
    warnings?: string[];
    /** Save; throws to show why it was refused. */
    onSave: (cls: string) => Promise<void>;
    onClose: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let cls = $state(current);
  let vocabulary = $state<Vocabulary | null>(null);
  let saving = $state(false);
  let error = $state('');

  async function save() {
    if (saving) return;
    saving = true;
    error = '';
    try {
      await onSave(cls.trim());
      onClose();
    } catch (err) {
      error = String(err);
    } finally {
      saving = false;
    }
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && !e.defaultPrevented) {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    }
  }

  onMount(() => {
    void loadVocabulary().then((v) => (vocabulary = v));
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop" onclick={onClose} role="presentation">
  <div
    class="dialog-modal"
    data-testid="table-class-dialog"
    onclick={(e) => e.stopPropagation()}
    onkeydown={onKeydown}
    role="dialog"
    aria-modal="true"
    aria-label="Class of table {table}"
    tabindex="-1"
  >
    <div class="header">
      <Tag size={18} />
      <span class="title">Class of table {table}</span>
    </div>

    <div class="body">
      <div class="field">
        <span class="field-label">What each row is</span>
        <TermPicker
          value={cls}
          options={vocabulary?.classes ?? []}
          loading={vocabulary === null}
          onChange={(v) => (cls = v)}
          label="Class"
          testid="table-class"
        />
      </div>
      {#if warnings.length > 0}
        <ul class="warnings" data-testid="table-class-warnings">
          {#each warnings as w (w)}
            <li class="warning-msg">{w}</li>
          {/each}
        </ul>
      {/if}
      {#if error}
        <div class="error-msg" role="alert">{error}</div>
      {/if}
    </div>

    <div class="dialog-footer">
      <button type="button" class="ghost-btn" data-testid="table-class-cancel" onclick={onClose}>Cancel</button>
      <button type="button" class="primary-btn" data-testid="table-class-confirm" onclick={() => void save()} disabled={saving}>Save</button>
    </div>
  </div>
</div>

<style>
  .dialog-modal {
    max-width: 460px;
    margin: auto 0;
  }
  .title {
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .warnings {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .warning-msg {
    color: var(--warning, #b45309);
    font-size: 0.85rem;
  }
  .dialog-footer {
    position: sticky;
    bottom: 0;
    justify-content: flex-end;
    background: var(--sidebar-bg);
    border-radius: 0 0 var(--radius-lg, 12px) var(--radius-lg, 12px);
  }
  .ghost-btn {
    border-radius: var(--radius);
    padding: 0.4rem 0.9rem;
    font-size: 0.85rem;
    font-weight: 500;
    cursor: pointer;
    background: none;
    color: var(--fg);
    border: 1px solid var(--border);
  }
</style>
