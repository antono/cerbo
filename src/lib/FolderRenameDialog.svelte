<script lang="ts">
  /**
   * Folder rename dialog (spec `vault-folder-name`, "Required rename in the
   * desktop app"): shown instead of a registered vault whose folder does not
   * end in `.cerbo`. Rename folder moves it to `<slug>.cerbo` next to it,
   * with its git history, and opens the vault; Cancel changes nothing and
   * leaves the vault closed.
   */
  import { onMount } from 'svelte';
  import { app, cancelFolderRename, runFolderRename } from './stores.svelte';

  const check = $derived(app.folderRename);
  const vaultName = $derived(app.vaults.find((v) => v.id === check?.id)?.name ?? check?.from ?? '');

  let renaming = $state(false);
  let error = $state<string | null>(null);
  let modalEl = $state<HTMLElement | null>(null);

  async function rename() {
    if (renaming) return;
    renaming = true;
    error = null;
    try {
      await runFolderRename();
    } catch (e) {
      error = String(e);
    } finally {
      renaming = false;
    }
  }

  function cancel() {
    if (renaming) return;
    cancelFolderRename();
  }

  onMount(() => {
    modalEl?.focus();
    // The dialog owns the keyboard while it is open. Escape cancels; Enter renames.
    function handleWindowKeydown(e: KeyboardEvent) {
      const target = e.target as HTMLElement | null;
      e.stopPropagation();
      if (e.key === 'Escape') {
        e.preventDefault();
        cancel();
      } else if (e.key === 'Enter' && target?.tagName !== 'BUTTON') {
        e.preventDefault();
        void rename();
      }
    }
    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => window.removeEventListener('keydown', handleWindowKeydown, true);
  });
</script>

{#if check}
  <div class="modal-backdrop" role="presentation">
    <div
      class="rename-modal"
      role="dialog"
      aria-modal="true"
      aria-labelledby="folder-rename-title"
      tabindex="-1"
      data-testid="folder-rename-dialog"
      data-vault={check.id}
      bind:this={modalEl}
    >
      <div class="modal-content">
        <h3 id="folder-rename-title">Rename the vault folder</h3>
        <p data-testid="folder-rename-text">
          Every Cerbo vault folder ends in <code>.cerbo</code>, so you and other programs can tell it is a vault.
          The folder of <strong>{vaultName}</strong> does not, so it is renamed before the vault opens. Its pages and
          git history stay as they are.
        </p>
        <p class="label">From</p>
        <p class="path" title={check.from} data-testid="folder-rename-from">{check.from}</p>
        <p class="label">To</p>
        <p class="path" title={check.to} data-testid="folder-rename-to">{check.to}</p>
        {#if error}
          <p class="error" role="alert" data-testid="folder-rename-error">{error}</p>
        {/if}
      </div>

      <div class="modal-actions">
        <button class="btn btn-ghost" onclick={cancel} disabled={renaming} data-testid="folder-rename-cancel">Cancel</button>
        <button class="btn btn-primary" onclick={rename} disabled={renaming} data-testid="folder-rename-rename">
          {renaming ? 'Renaming…' : 'Rename folder'}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.4);
    backdrop-filter: blur(2px);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 1000;
    padding: 1rem;
  }

  .rename-modal {
    width: 100%;
    max-width: 520px;
    max-height: calc(100vh - 2rem);
    overflow-y: auto;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg, 12px);
    box-shadow: 0 10px 40px rgba(0, 0, 0, 0.2);
    display: flex;
    flex-direction: column;
    outline: none;
  }

  .modal-content {
    padding: 1.5rem;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  h3 {
    margin: 0 0 0.25rem;
    font-size: 1.25rem;
    font-weight: 700;
  }

  p {
    margin: 0;
    color: var(--muted-foreground);
    font-size: 0.95rem;
    line-height: 1.5;
  }

  .label {
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--fg);
  }

  .path {
    font-family: var(--font-mono, monospace);
    font-size: 0.85rem;
    overflow-wrap: anywhere;
  }

  .error {
    color: #dc2626;
    white-space: pre-wrap;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 0.75rem;
    padding: 1rem 1.5rem;
    background: var(--sidebar-bg);
    border-top: 1px solid var(--border);
  }

  .btn {
    padding: 0.5rem 1.25rem;
    border-radius: var(--radius);
    font-size: 0.9rem;
    font-weight: 600;
    cursor: pointer;
    border: 1px solid transparent;
  }

  .btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .btn-ghost {
    background: transparent;
    border-color: var(--border);
    color: var(--fg);
  }

  .btn-primary {
    background: var(--primary);
    color: var(--primary-foreground, #fff);
  }
</style>
