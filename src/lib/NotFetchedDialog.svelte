<script lang="ts">
  /**
   * Fetch dialog (spec `vault-git`, "Uninitialised submodule", scenario
   * "Project cloned without recursion"): shown instead of a registered vault
   * whose folder is an empty submodule of a code project. It says the vault
   * data is not fetched; Fetch initialises only that submodule (through
   * cerboid, with the stored credentials) and opens the vault; Cancel changes
   * nothing and leaves the vault closed.
   */
  import { onMount } from 'svelte';
  import { app, cancelFetch, runFetch } from './stores.svelte';

  const prompt = $derived(app.notFetched);
  const check = $derived(prompt?.check);
  const vaultName = $derived(app.vaults.find((v) => v.id === prompt?.vaultId)?.name ?? check?.path ?? '');

  let fetching = $state(false);
  let error = $state<string | null>(null);
  let modalEl = $state<HTMLElement | null>(null);

  async function fetchVault() {
    if (fetching) return;
    fetching = true;
    error = null;
    try {
      await runFetch();
    } catch (e) {
      error = typeof e === 'object' && e && 'message' in e ? String((e as { message: unknown }).message) : String(e);
    } finally {
      fetching = false;
    }
  }

  function cancel() {
    if (fetching) return;
    cancelFetch();
  }

  onMount(() => {
    modalEl?.focus();
    // The dialog owns the keyboard while it is open. Escape cancels; Enter fetches.
    function handleWindowKeydown(e: KeyboardEvent) {
      const target = e.target as HTMLElement | null;
      e.stopPropagation();
      if (e.key === 'Escape') {
        e.preventDefault();
        cancel();
      } else if (e.key === 'Enter' && target?.tagName !== 'BUTTON') {
        e.preventDefault();
        void fetchVault();
      }
    }
    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => window.removeEventListener('keydown', handleWindowKeydown, true);
  });
</script>

{#if prompt && check}
  <div class="modal-backdrop" role="presentation">
    <div
      class="fetch-modal"
      role="dialog"
      aria-modal="true"
      aria-labelledby="not-fetched-title"
      tabindex="-1"
      data-testid="not-fetched-dialog"
      bind:this={modalEl}
    >
      <div class="modal-content">
        <h3 id="not-fetched-title">Vault data not fetched</h3>
        <p data-testid="not-fetched-text">
          <strong>{vaultName}</strong> is a submodule of a code project that was cloned without its submodules,
          so its folder is empty. Fetch downloads this vault only; the project itself is not changed.
        </p>
        <p class="path" title={check.path}>{check.path}</p>
        <p class="project">Project: <span class="path-inline" title={check.project}>{check.project}</span></p>
        {#if error}
          <p class="error" role="alert" data-testid="not-fetched-error">{error}</p>
        {/if}
      </div>

      <div class="modal-actions">
        <button class="btn btn-ghost" onclick={cancel} disabled={fetching} data-testid="not-fetched-cancel">Cancel</button>
        <button class="btn btn-primary" onclick={fetchVault} disabled={fetching} data-testid="not-fetched-fetch">
          {fetching ? 'Fetching…' : 'Fetch'}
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

  .fetch-modal {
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
    gap: 0.75rem;
  }

  h3 {
    margin: 0;
    font-size: 1.25rem;
    font-weight: 700;
  }

  p {
    margin: 0;
    color: var(--muted-foreground);
    font-size: 0.95rem;
    line-height: 1.5;
  }

  .path,
  .path-inline {
    font-family: var(--font-mono, monospace);
    font-size: 0.85rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .error {
    color: #dc2626;
    white-space: pre-wrap;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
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
