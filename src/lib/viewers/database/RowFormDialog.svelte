<script lang="ts">
  /**
   * The row form on a phone-sized window (spec `database-editing`, "Row form
   * on a phone"): one labelled field per visible column, Save, Cancel and,
   * for an existing row, Delete row. A new row is written only on Save. A
   * value that does not fit its type marks its field and nothing is saved.
   */
  import { Rows3 } from 'lucide-svelte';
  import type { DatabaseData, DatabaseTable } from './database';
  import RefPicker from './RefPicker.svelte';
  import { cellView, pageOptions, refOptions, refusal, type PageRef } from './types';

  let {
    data,
    table,
    row,
    pages,
    onSave,
    onDelete,
    onClose,
  }: {
    data: DatabaseData;
    table: DatabaseTable;
    /** The row's position, or null for a new row. */
    row: number | null;
    pages: readonly PageRef[];
    /** Save the values (in column order); throws to show why it was refused. */
    onSave: (values: string[]) => Promise<void>;
    onDelete: () => void;
    onClose: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let values = $state<string[]>(row === null ? table.columns.map(() => '') : [...table.rows[row]]);
  // svelte-ignore state_referenced_locally
  const stored = row === null ? null : [...table.rows[row]];
  let picking = $state<number | null>(null);
  let saving = $state(false);
  let error = $state('');

  // Only fields the person changed are checked: a stored invalid value left
  // as it is does not block the row (spec "Invalid stored cells").
  const problems = $derived(
    table.columns.map((c, i) => (stored && values[i] === stored[i] ? null : refusal(c, values[i], data, pages))),
  );

  async function save() {
    if (saving) return;
    if (problems.some((p) => p !== null)) {
      error = problems.find((p) => p !== null)!;
      return;
    }
    saving = true;
    error = '';
    try {
      await onSave(values);
      onClose();
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }

  function label(i: number): string {
    const c = table.columns[i];
    return cellView(c, values[i], data, pages).text || 'None';
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop" onclick={onClose} role="presentation">
  <div
    class="dialog-modal"
    data-testid="row-form-dialog"
    onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => {
      if (e.key === 'Escape' && !e.defaultPrevented) {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    }}
    role="dialog"
    aria-modal="true"
    aria-label={row === null ? 'New row' : 'Edit row'}
    tabindex="-1"
  >
    <div class="header">
      <Rows3 size={18} />
      <span class="title">{row === null ? 'New row' : 'Edit row'} · {table.name}</span>
    </div>

    <form
      class="body"
      onsubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      {#each table.columns as c, i (c.name)}
        <div class="field">
          <label class="field-label" for="row-field-{i}">{c.name}</label>
          {#if c.type === 'bool'}
            <input
              id="row-field-{i}"
              type="checkbox"
              class="check"
              data-testid="row-field"
              data-column={c.name}
              checked={values[i] === 'true'}
              onchange={(e) => (values[i] = (e.currentTarget as HTMLInputElement).checked ? 'true' : 'false')}
            />
          {:else if c.type === 'ref' || c.type === 'page'}
            {#if picking === i}
              <RefPicker
                value={values[i]}
                options={c.type === 'ref' ? refOptions(data, c.ref) : pageOptions(pages)}
                label={c.name}
                onPick={(v) => {
                  values[i] = v;
                  picking = null;
                }}
                onCancel={() => (picking = null)}
              />
            {:else}
              <button
                id="row-field-{i}"
                type="button"
                class="choice"
                data-testid="row-field"
                data-column={c.name}
                onclick={() => (picking = i)}>{label(i)}</button
              >
            {/if}
          {:else}
            <input
              id="row-field-{i}"
              class="dialog-input"
              class:invalid={problems[i] !== null}
              aria-invalid={problems[i] !== null}
              data-testid="row-field"
              data-column={c.name}
              inputmode={c.type === 'number' ? 'decimal' : undefined}
              placeholder={c.type === 'date' ? 'YYYY-MM-DD' : ''}
              bind:value={values[i]}
              autocomplete="off"
            />
          {/if}
          {#if problems[i]}
            <div class="error-msg">{problems[i]}</div>
          {/if}
        </div>
      {/each}
      {#if error}
        <div class="error-msg" role="alert" data-testid="row-form-error">{error}</div>
      {/if}
      <button type="submit" hidden aria-hidden="true" tabindex="-1"></button>
    </form>

    <div class="dialog-footer">
      {#if row !== null}
        <button type="button" class="danger-btn" data-testid="row-form-delete" onclick={onDelete}>Delete row</button>
      {/if}
      <span class="spacer"></span>
      <button type="button" class="ghost-btn" data-testid="row-form-cancel" onclick={onClose}>Cancel</button>
      <button type="button" class="primary-btn" data-testid="row-form-save" disabled={saving} onclick={() => void save()}>
        {saving ? 'Saving…' : 'Save'}
      </button>
    </div>
  </div>
</div>

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.4);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: 0.75rem;
    z-index: 1000;
    overflow-y: auto;
  }
  .dialog-modal {
    width: 100%;
    max-width: 460px;
    margin: auto 0;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg, 12px);
    box-shadow: 0 10px 40px rgba(0, 0, 0, 0.2);
    display: flex;
    flex-direction: column;
  }
  .header {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--border);
    background: var(--sidebar-bg);
    border-radius: var(--radius-lg, 12px) var(--radius-lg, 12px) 0 0;
  }
  .title {
    font-size: 0.9rem;
    font-weight: 600;
    color: var(--muted-foreground);
  }
  .body {
    padding: 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .field-label {
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--muted-foreground);
  }
  .dialog-input,
  .choice {
    background: transparent;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 0.6rem 0.75rem;
    font: inherit;
    font-size: 1rem;
    color: var(--fg);
    text-align: left;
    min-height: 44px;
  }
  .dialog-input.invalid {
    border-color: #ef4444;
  }
  .check {
    width: 24px;
    height: 24px;
  }
  .error-msg {
    color: #ef4444;
    font-size: 0.85rem;
  }
  .dialog-footer {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.75rem 1rem;
    background: var(--sidebar-bg);
    border-top: 1px solid var(--border);
    border-radius: 0 0 var(--radius-lg, 12px) var(--radius-lg, 12px);
  }
  .spacer {
    flex: 1;
  }
  .primary-btn,
  .ghost-btn,
  .danger-btn {
    border-radius: var(--radius);
    padding: 0.5rem 0.9rem;
    font-size: 0.9rem;
    font-weight: 500;
    cursor: pointer;
    min-height: 40px;
  }
  .primary-btn {
    background: var(--primary);
    color: var(--primary-foreground);
    border: none;
  }
  .ghost-btn {
    background: none;
    color: var(--fg);
    border: 1px solid var(--border);
  }
  .danger-btn {
    background: none;
    color: #ef4444;
    border: 1px solid #ef4444;
  }
</style>
