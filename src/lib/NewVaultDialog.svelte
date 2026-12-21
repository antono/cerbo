<script lang="ts">
  /**
   * "New vault" (spec `vault-storage`, "Create a vault in storage"): a name
   * and an optional folder. Without a folder the vault goes into Cerbo's
   * vault storage, `<storage>/<slug>.cerbo` (spec `vault-folder-name`), which
   * the dialog shows as the name is typed; a folder must be missing or empty
   * and end in `.cerbo`. The new vault is registered and opened.
   */
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { open } from '@tauri-apps/plugin-dialog';
  import { homeDir } from '@tauri-apps/api/path';
  import { PackagePlus } from 'lucide-svelte';
  import { createVault } from './stores.svelte';
  import { joinPath } from './clone-vault';
  import { newVaultProblem, vaultFolderName } from './vault-storage';
  import { IS_MOBILE } from './platform';

  let { onClose }: { onClose: () => void } = $props();

  let name = $state('');
  let path = $state('');
  let storage = $state('');
  let busy = $state(false);
  let error = $state('');
  let nameInput = $state<HTMLInputElement | null>(null);

  const problem = $derived(newVaultProblem(name, path));
  const folder = $derived(vaultFolderName(name));
  const canSubmit = $derived(!busy && problem === null);

  async function chooseFolder() {
    const selected = await open({ directory: true, multiple: false, defaultPath: await homeDir() });
    if (!selected || typeof selected !== 'string') return;
    path = joinPath(selected, folder ?? '');
  }

  async function run() {
    if (!canSubmit) return;
    busy = true;
    error = '';
    try {
      await createVault(name, path);
    } catch (e) {
      error = String(e);
      busy = false;
      return;
    }
    busy = false;
    onClose();
  }

  onMount(() => {
    nameInput?.focus();
    invoke<string>('vault_storage_dir')
      .then((dir) => (storage = dir))
      .catch((e) => (error = String(e)));
    function handleWindowKeydown(e: KeyboardEvent) {
      e.stopPropagation();
      if (e.key === 'Escape' && !busy) {
        e.preventDefault();
        onClose();
      }
    }
    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => window.removeEventListener('keydown', handleWindowKeydown, true);
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop" onclick={() => !busy && onClose()} role="presentation">
  <div
    class="dialog-modal new-vault"
    onclick={(e) => e.stopPropagation()}
    role="dialog"
    aria-modal="true"
    aria-label="New vault"
    tabindex="-1"
    data-testid="new-vault-dialog"
  >
    <div class="header">
      <PackagePlus size={18} class="icon" />
      <span class="title">New vault</span>
    </div>

    <form class="body" onsubmit={(e) => { e.preventDefault(); void run(); }}>
      <label class="field">
        <span class="field-label">Name</span>
        <input
          type="text"
          placeholder="Notes"
          bind:value={name}
          bind:this={nameInput}
          disabled={busy}
          autocomplete="off"
          data-testid="new-vault-name"
        />
      </label>
      <!-- A phone has no folder picker and no shared folders: its vaults always
           go into Cerbo's storage, inside the app's own storage. -->
      {#if !IS_MOBILE}
        <label class="field">
          <span class="field-label">Folder <span class="optional">(optional)</span></span>
          <div class="row">
            <input
              type="text"
              placeholder="Cerbo's vault storage"
              bind:value={path}
              disabled={busy}
              autocomplete="off"
              spellcheck="false"
              data-testid="new-vault-path"
            />
            <button type="button" class="secondary-btn" onclick={chooseFolder} disabled={busy}>Choose…</button>
          </div>
          {#if path.trim()}
            <span class="hint">The folder must be missing or empty, and its name must end in <code>.cerbo</code>.</span>
          {:else if storage}
            <span class="hint" data-testid="new-vault-storage">
              Leave empty to keep the vault in <code>{storage}</code>{#if folder}, as <code data-testid="new-vault-folder">{folder}</code>{/if}
            </span>
          {/if}
        </label>
      {/if}

      {#if IS_MOBILE && folder}
        <span class="hint" data-testid="new-vault-folder">Its folder: <code>{folder}</code></span>
      {/if}
      {#if name.trim() && problem}
        <div class="hint" data-testid="new-vault-problem">{problem}</div>
      {/if}
      {#if busy}
        <div class="message" role="status">Creating…</div>
      {/if}
      {#if error}
        <div class="error-msg" role="alert" data-testid="new-vault-error">{error}</div>
      {/if}
      <!-- Enter in a field submits the form. -->
      <button type="submit" hidden aria-hidden="true" tabindex="-1"></button>
    </form>

    <div class="dialog-footer">
      <div class="shortcuts"><span><kbd>esc</kbd> to cancel</span></div>
      <div class="buttons">
        <button type="button" class="secondary-btn" onclick={onClose} disabled={busy}>Cancel</button>
        <button type="button" class="primary-btn" onclick={() => run()} disabled={!canSubmit} data-testid="new-vault-submit">Create</button>
      </div>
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
    /* The dialog fits the visible screen (phones too): a capped top gap, room below. */
    padding: min(15dvh, 6rem) 16px 16px;
    z-index: 1000;
  }
  .dialog-modal {
    width: 100%;
    max-width: 540px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg, 12px);
    box-shadow: 0 10px 40px rgba(0, 0, 0, 0.2);
    display: flex;
    flex-direction: column;
    max-height: 100%;
    min-height: 0;
  }
  .header {
    display: flex;
    align-items: center;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--border);
    gap: 0.75rem;
    background: var(--sidebar-bg);
    border-radius: var(--radius-lg, 12px) var(--radius-lg, 12px) 0 0;
  }
  .header .title {
    font-size: 0.9rem;
    font-weight: 600;
    color: var(--muted-foreground);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .body {
    padding: 1.25rem 1.5rem;
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
  }
  .hint {
    font-size: 0.85rem;
    color: var(--muted-foreground);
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
    text-transform: uppercase;
  }
  .optional {
    font-weight: 400;
    text-transform: none;
  }
  .hint code {
    overflow-wrap: anywhere;
  }
  .row {
    display: flex;
    gap: 0.5rem;
  }
  input {
    flex: 1;
    min-width: 0;
    padding: 0.45rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
  }
  .secondary-btn {
    padding: 0.4rem 0.8rem;
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    background: var(--bg);
    color: var(--fg);
    cursor: pointer;
    font: inherit;
    font-size: 0.85rem;
  }
  .secondary-btn:disabled,
  .primary-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .message {
    font-size: 0.85rem;
  }
  .error-msg {
    font-size: 0.85rem;
    color: #ef4444;
    overflow-wrap: anywhere;
  }
  .dialog-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.75rem 1rem;
    border-top: 1px solid var(--border);
  }
  .buttons {
    display: flex;
    gap: 0.5rem;
  }
  .shortcuts {
    font-size: 0.75rem;
    color: var(--muted-foreground);
  }
  .primary-btn {
    padding: 0.4rem 1rem;
    border: none;
    border-radius: var(--radius, 8px);
    background: var(--primary);
    color: var(--primary-foreground);
    cursor: pointer;
    font: inherit;
    font-size: 0.85rem;
  }
</style>
