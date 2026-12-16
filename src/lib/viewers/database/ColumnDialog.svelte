<script lang="ts">
  /**
   * Add a column or change a column's type (spec `database-editing`,
   * "Columns", "Changing a column type"): a name (when adding), a type and,
   * for a `ref` column, the table it points to. Core checks the rest; its
   * refusal is shown here and the dialog stays open.
   */
  import { onMount } from 'svelte';
  import { Columns3 } from 'lucide-svelte';
  import OptionSelect from '#lib/components/OptionSelect.svelte';
  import { COLUMN_TYPE_LABELS, COLUMN_TYPES } from './types';

  let {
    heading,
    testid,
    name: initialName = null,
    type: initialType = 'string',
    ref: initialRef,
    tables,
    confirmLabel,
    onSave,
    onClose,
  }: {
    heading: string;
    /** Prefix of test ids: `<testid>-dialog`, `-name`, `-type`, `-ref`, `-confirm`. */
    testid: string;
    /** The column name field's start value; null leaves the field out (change type). */
    name?: string | null;
    type?: string;
    ref?: string;
    /** Tables a `ref` column can point to. */
    tables: string[];
    confirmLabel: string;
    /** Save; throws to show why it was refused. */
    onSave: (column: { name: string; type: string; ref?: string }) => Promise<void>;
    onClose: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let name = $state(initialName ?? '');
  // svelte-ignore state_referenced_locally
  let type = $state(initialType);
  // svelte-ignore state_referenced_locally
  let ref = $state(initialRef ?? tables[0] ?? '');
  let saving = $state(false);
  let error = $state('');
  let nameEl = $state<HTMLInputElement | null>(null);

  const withName = $derived(initialName !== null);
  const validation = $derived(
    withName && name.trim() === ''
      ? 'name must not be empty'
      : withName && name.trim() === 'id'
        ? '"id" is reserved for the row ids'
        : type === 'ref' && !ref
          ? 'choose the table it points to'
          : null,
  );

  async function save(e?: Event) {
    e?.preventDefault();
    if (saving || validation !== null) return;
    saving = true;
    error = '';
    try {
      await onSave({ name: name.trim(), type, ref: type === 'ref' ? ref : undefined });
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

  onMount(() => nameEl?.focus());
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop" onclick={onClose} role="presentation">
  <div
    class="dialog-modal"
    data-testid="{testid}-dialog"
    onclick={(e) => e.stopPropagation()}
    onkeydown={onKeydown}
    role="dialog"
    aria-modal="true"
    aria-label={heading}
    tabindex="-1"
  >
    <div class="header">
      <Columns3 size={18} />
      <span class="title">{heading}</span>
    </div>

    <form class="body" onsubmit={save}>
      {#if withName}
        <div class="field">
          <label for="{testid}-name" class="field-label">Name</label>
          <input
            id="{testid}-name"
            data-testid="{testid}-name"
            class="dialog-input"
            class:invalid={validation !== null && name !== ''}
            bind:this={nameEl}
            bind:value={name}
            spellcheck="false"
            autocomplete="off"
            disabled={saving}
          />
        </div>
      {/if}
      <div class="field">
        <span class="field-label">Type</span>
        <OptionSelect
          value={type}
          options={COLUMN_TYPES.map((t) => ({ value: t, label: COLUMN_TYPE_LABELS[t] }))}
          onChange={(v) => (type = v)}
          label="Column type"
          testid="{testid}-type"
        />
      </div>
      {#if type === 'ref'}
        <div class="field">
          <span class="field-label">Points to table</span>
          <OptionSelect
            value={ref || null}
            options={tables.map((t) => ({ value: t, label: t }))}
            onChange={(v) => (ref = v)}
            label="Table it points to"
            testid="{testid}-ref"
          />
        </div>
      {/if}
      {#if validation && (name !== '' || !withName)}
        <div class="error-msg">{validation}</div>
      {/if}
      {#if error}
        <div class="error-msg" role="alert">{error}</div>
      {/if}
      <button type="submit" hidden aria-hidden="true" tabindex="-1"></button>
    </form>

    <div class="dialog-footer">
      <button type="button" class="ghost-btn" data-testid="{testid}-cancel" onclick={onClose}>Cancel</button>
      <button
        type="button"
        class="primary-btn"
        data-testid="{testid}-confirm"
        onclick={() => save()}
        disabled={saving || validation !== null}
      >
        {confirmLabel}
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
    padding: 15vh 0.75rem 0.75rem;
    z-index: 1000;
    overflow-y: auto;
  }
  .dialog-modal {
    width: 100%;
    max-width: 460px;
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
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .body {
    padding: 1.25rem;
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .field-label {
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--muted-foreground);
    text-transform: uppercase;
  }
  .dialog-input {
    background: transparent;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 0.6rem 0.8rem;
    font-size: 1rem;
    color: var(--fg);
    outline: none;
  }
  .dialog-input:focus {
    border-color: var(--primary);
  }
  .dialog-input.invalid {
    border-color: #ef4444;
  }
  .error-msg {
    color: #ef4444;
    font-size: 0.85rem;
  }
  .dialog-footer {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    padding: 0.75rem 1rem;
    background: var(--sidebar-bg);
    border-top: 1px solid var(--border);
    border-radius: 0 0 var(--radius-lg, 12px) var(--radius-lg, 12px);
  }
  .primary-btn,
  .ghost-btn {
    border-radius: var(--radius);
    padding: 0.4rem 0.9rem;
    font-size: 0.85rem;
    font-weight: 500;
    cursor: pointer;
  }
  .primary-btn {
    background: var(--primary);
    color: var(--primary-foreground);
    border: none;
  }
  .primary-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .ghost-btn {
    background: none;
    color: var(--fg);
    border: 1px solid var(--border);
  }
</style>
