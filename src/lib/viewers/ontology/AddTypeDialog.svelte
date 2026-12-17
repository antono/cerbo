<script lang="ts">
  /**
   * Add a type to a vocabulary the vault owns (spec `ontology-viewer`,
   * "Adding a type to a vault-owned vocabulary"): a name, an optional label,
   * description and parent among the vocabulary's classes. Core checks the
   * name; its refusal is shown here and the dialog stays open.
   */
  import { onMount } from 'svelte';
  import { BookA } from 'lucide-svelte';
  import OptionSelect from '#lib/components/OptionSelect.svelte';
  import type { Ref } from './ontology';

  let {
    classes,
    parent: initialParent = null,
    onSave,
    onClose,
  }: {
    /** Classes the new type can sit under. */
    classes: Ref[];
    /** The parent chosen at first (the selected class), or null. */
    parent?: string | null;
    /** Save; throws to show why it was refused. */
    onSave: (type: { name: string; label: string; comment: string; parent: string | null }) => Promise<void>;
    onClose: () => void;
  } = $props();

  const NONE = '';
  let name = $state('');
  let label = $state('');
  let comment = $state('');
  // svelte-ignore state_referenced_locally
  let parent = $state(initialParent ?? NONE);
  let saving = $state(false);
  let error = $state('');
  let nameEl = $state<HTMLInputElement | null>(null);

  const validation = $derived(
    name.trim() === ''
      ? 'name must not be empty'
      : !/^[A-Za-z][A-Za-z0-9_-]*$/.test(name.trim())
        ? 'use letters, digits, _ and -, starting with a letter'
        : null,
  );

  async function save(e?: Event) {
    e?.preventDefault();
    if (saving || validation !== null) return;
    saving = true;
    error = '';
    try {
      await onSave({ name: name.trim(), label: label.trim(), comment: comment.trim(), parent: parent || null });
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
    data-testid="add-type-dialog"
    onclick={(e) => e.stopPropagation()}
    onkeydown={onKeydown}
    role="dialog"
    aria-modal="true"
    aria-label="Add type"
    tabindex="-1"
  >
    <div class="header">
      <BookA size={18} />
      <span class="title">Add type</span>
    </div>

    <form class="body" onsubmit={save}>
      <div class="field">
        <label for="add-type-name" class="field-label">Name</label>
        <input
          id="add-type-name"
          data-testid="add-type-name"
          class="dialog-input"
          class:invalid={validation !== null && name !== ''}
          bind:this={nameEl}
          bind:value={name}
          placeholder="Recipe"
          spellcheck="false"
          autocomplete="off"
          disabled={saving}
        />
      </div>
      <div class="field">
        <label for="add-type-label" class="field-label">Label</label>
        <input id="add-type-label" data-testid="add-type-label" class="dialog-input" bind:value={label} placeholder={name || 'Optional'} disabled={saving} />
      </div>
      <div class="field">
        <label for="add-type-comment" class="field-label">Description</label>
        <textarea id="add-type-comment" data-testid="add-type-comment" class="dialog-input" rows="2" bind:value={comment} placeholder="Optional" disabled={saving}></textarea>
      </div>
      <div class="field">
        <span class="field-label">Parent</span>
        <OptionSelect
          value={parent}
          options={[{ value: NONE, label: 'None' }, ...classes.map((c) => ({ value: c.iri, label: c.name }))]}
          onChange={(v) => (parent = v)}
          label="Parent type"
          testid="add-type-parent"
        />
      </div>
      {#if validation && name !== ''}
        <div class="error-msg">{validation}</div>
      {/if}
      {#if error}
        <div class="error-msg" role="alert">{error}</div>
      {/if}
      <button type="submit" hidden aria-hidden="true" tabindex="-1"></button>
    </form>

    <div class="dialog-footer">
      <button type="button" class="ghost-btn" data-testid="add-type-cancel" onclick={onClose}>Cancel</button>
      <button type="button" class="primary-btn" data-testid="add-type-confirm" onclick={() => save()} disabled={saving || validation !== null}>
        Add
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
  textarea.dialog-input {
    font: inherit;
    resize: vertical;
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
