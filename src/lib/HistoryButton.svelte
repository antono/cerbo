<script lang="ts">
  /**
   * The History button in the toolbar, next to the git indicator (change
   * `add-vault-history`, spec `vault-history-view`): shows the vault history
   * in the main area, in place of the editor or viewer. Git-backed vaults
   * only: without a git status there is no history to show.
   */
  import { History } from 'lucide-svelte';
  import { app, toggleMainView } from './stores.svelte';
  import { gitState } from './git.svelte';

  let shown = $derived(app.mainView === 'history');
  let gitBacked = $derived(gitState.vaultId === app.activeVaultId && gitState.status !== null);
</script>

{#if gitBacked}
  <button
    class="view-btn"
    class:shown
    data-testid="vault-history-button"
    title="Vault history"
    aria-label="Vault history"
    aria-pressed={shown}
    onclick={() => toggleMainView('history')}
  >
    <History size={14} />
  </button>
{/if}

<style>
  .view-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 28px;
    padding: 0 0.45rem;
    flex-shrink: 0;
    background: none;
    border: none;
    border-radius: var(--radius);
    color: var(--muted-foreground);
    cursor: pointer;
    transition: background 0.15s, color 0.15s;
  }

  .view-btn:hover,
  .view-btn:focus-visible,
  .view-btn.shown {
    background: var(--accent-hover);
    color: var(--fg);
    outline: none;
  }

  @media (pointer: coarse), (any-pointer: coarse) and (max-width: 768px) {
    .view-btn {
      height: var(--tap-target);
      padding: 0 0.6rem;
    }
  }
</style>
