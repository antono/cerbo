<script lang="ts">
  /**
   * The Sync button in the toolbar, next to the git status indicator: one
   * click fetches, merges and pushes (`runSync`, the same as "Sync with
   * remote" in command mode). Shown only for a git-backed vault with a
   * remote. It stands out while there are commits to push or to pull, and
   * spins while a sync runs; what the sync did shows in the sync notice.
   */
  import { RefreshCw } from 'lucide-svelte';
  import { app } from './stores.svelte';
  import { gitState } from './git.svelte';
  import { runSync, syncState } from './git-sync.svelte';
  import { syncButtonView } from './git-status';

  let { compact = false }: { compact?: boolean } = $props();

  let status = $derived(gitState.status);
  let view = $derived(status ? syncButtonView(status) : null);
  let running = $derived(syncState.running !== null && syncState.running === app.activeVaultId);
  let title = $derived(running ? 'Syncing…' : (view?.title ?? ''));

  function sync() {
    if (app.activeVaultId) void runSync(app.activeVaultId);
  }
</script>

{#if view}
  <button
    type="button"
    class="git-sync"
    class:compact
    class:pending={view.pending}
    class:running
    data-testid="git-sync"
    data-pending={view.pending ? '1' : '0'}
    aria-busy={running}
    disabled={syncState.running !== null}
    {title}
    aria-label={title}
    onclick={sync}
  >
    <RefreshCw size={14} />
    {#if !compact}<span>{running ? 'Syncing…' : 'Sync'}</span>{/if}
  </button>
{/if}

<style>
  .git-sync {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    height: 28px;
    padding: 0 0.5rem;
    flex-shrink: 0;
    background: none;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    color: var(--muted-foreground);
    font: inherit;
    font-size: 0.75rem;
    cursor: pointer;
    white-space: nowrap;
    transition: background 0.15s, color 0.15s, border-color 0.15s;
  }

  .git-sync.compact {
    width: 28px;
    padding: 0;
    justify-content: center;
  }

  .git-sync.pending {
    border-color: var(--primary);
    color: var(--primary);
  }

  .git-sync:hover:not(:disabled),
  .git-sync:focus-visible {
    background: var(--accent-hover);
    color: var(--fg);
    outline: none;
  }

  .git-sync:disabled:not(.running) {
    opacity: 0.4;
    cursor: default;
  }

  .git-sync.running {
    cursor: progress;
  }

  .git-sync.running :global(svg) {
    animation: git-sync-spin 1s linear infinite;
  }

  @keyframes git-sync-spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .git-sync.running :global(svg) {
      animation: none;
    }
  }

  @media (pointer: coarse), (any-pointer: coarse) and (max-width: 768px) {
    .git-sync {
      height: var(--tap-target);
      padding: 0 0.6rem;
    }

    .git-sync.compact {
      width: var(--tap-target);
      padding: 0;
    }
  }
</style>
