<script lang="ts">
  /**
   * Rename an object that is not a page: a view (spec `object-creation`,
   * "Rename and delete a view"; also opened on a view just made by New ▸ View,
   * with "Untitled view" selected, so typing names it) or a tree object such
   * as an attachment (spec `object-tree`, "Object row actions"). Only the
   * title changes; an attachment's file keeps its name.
   */
  import { onMount } from 'svelte';
  import type { FilePlus } from 'lucide-svelte';

  let {
    current,
    heading,
    icon: Icon,
    testid,
    onRename,
    onClose,
  }: {
    /** The title now. */
    current: string;
    /** "Rename View", "Rename Attachment". */
    heading: string;
    icon: typeof FilePlus;
    /** Prefix of the dialog's test ids: `<testid>-dialog`, `-input`, `-confirm`. */
    testid: string;
    /** Rename to the trimmed title; throws to show why it failed. */
    onRename: (title: string) => Promise<void>;
    onClose: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let title = $state(current);
  let renaming = $state(false);
  let error = $state('');
  let inputEl = $state<HTMLInputElement | null>(null);

  const validation = $derived(title.trim() === '' ? 'name must not be empty' : null);

  async function handleRename() {
    if (renaming || validation !== null) return;
    if (title.trim() === current) {
      onClose();
      return;
    }
    renaming = true;
    error = '';
    try {
      await onRename(title.trim());
      onClose();
    } catch (e) {
      error = String(e);
    } finally {
      renaming = false;
    }
  }

  onMount(() => {
    inputEl?.focus();
    inputEl?.setSelectionRange(0, inputEl.value.length);

    function handleWindowKeydown(e: KeyboardEvent) {
      if (e.key === 'Escape') {
        e.preventDefault();
        onClose();
      } else if (e.key === 'Enter') {
        e.preventDefault();
        handleRename();
      }
    }

    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => window.removeEventListener('keydown', handleWindowKeydown, true);
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop" onclick={onClose} role="presentation">
  <div
    class="dialog-modal"
    data-testid="{testid}-dialog"
    onclick={(e) => e.stopPropagation()}
    role="dialog"
    aria-modal="true"
    aria-label={heading}
    tabindex="-1"
  >
    <div class="header">
      <Icon size={18} class="icon" />
      <span class="title">{heading}</span>
    </div>

    <div class="input-wrap">
      <div class="field">
        <label for="{testid}-input" class="field-label">Name</label>
        <input
          id="{testid}-input"
          data-testid="{testid}-input"
          bind:this={inputEl}
          bind:value={title}
          placeholder="name"
          class="dialog-input"
          class:invalid={validation !== null}
          spellcheck="false"
          autocomplete="off"
          disabled={renaming}
        />
        {#if validation}
          <div class="error-msg">{validation}</div>
        {/if}
      </div>

      {#if error}
        <div class="error-msg">{error}</div>
      {/if}
    </div>

    <div class="dialog-footer">
      <div class="shortcuts">
        <span><kbd>↵</kbd> to rename</span>
        <span><kbd>esc</kbd> to close</span>
      </div>
      <button
        type="button"
        class="primary-btn"
        data-testid="{testid}-confirm"
        onclick={handleRename}
        disabled={renaming || validation !== null}
      >
        {renaming ? 'Renaming…' : 'Rename'}
      </button>
    </div>
  </div>
</div>

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.4);
    backdrop-filter: blur(2px);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding-top: 20vh;
    z-index: 1000;
  }
  .dialog-modal {
    width: 100%;
    max-width: 500px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg, 12px);
    box-shadow: 0 10px 40px rgba(0, 0, 0, 0.2);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .header {
    display: flex;
    align-items: center;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--border);
    gap: 0.75rem;
    background: var(--sidebar-bg);
  }
  .header .title {
    font-size: 0.9rem;
    font-weight: 600;
    color: var(--muted-foreground);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .input-wrap {
    padding: 1.5rem;
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .field-label {
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--muted-foreground);
    text-transform: uppercase;
  }
  .dialog-input {
    flex: 1;
    min-width: 0;
    background: transparent;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 0.75rem 1rem;
    font-size: 1rem;
    color: var(--fg);
    outline: none;
    transition: border-color 0.2s;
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
    align-items: center;
    justify-content: space-between;
    padding: 0.75rem 1rem;
    background: var(--sidebar-bg);
    border-top: 1px solid var(--border);
  }
  .shortcuts {
    display: flex;
    gap: 1.5rem;
    font-size: 0.7rem;
    color: var(--muted-foreground);
  }
  kbd {
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 3px;
    padding: 0 4px;
    font-family: inherit;
    font-size: 0.8em;
    box-shadow: 0 1px 0 rgba(0, 0, 0, 0.1);
  }
  .primary-btn {
    background: var(--primary);
    color: var(--primary-foreground);
    border: none;
    border-radius: var(--radius);
    padding: 0.4rem 0.9rem;
    font-size: 0.85rem;
    font-weight: 500;
    cursor: pointer;
  }
  .primary-btn:hover:not(:disabled) {
    background: var(--primary-hover);
  }
  .primary-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
</style>
