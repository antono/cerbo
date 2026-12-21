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
  .dialog-modal {
    max-width: 460px;
  }
  .title {
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .dialog-input.invalid {
    border-color: #ef4444;
  }
  .dialog-footer {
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
