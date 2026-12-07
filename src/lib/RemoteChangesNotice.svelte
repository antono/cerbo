<script lang="ts">
  /**
   * The in-app notification of remote changes and of the sync it offers
   * (change `add-vault-git`, task 9.3; spec `vault-git` "Notify about remote
   * changes": the number of new commits, their subjects, and Sync). One card
   * per vault, in the window's corner; the OS notification for an unfocused
   * window is shown by `git-sync.svelte.ts`. After Sync the card says what
   * happened: synced, stopped on conflicts (Resolve), or refused for
   * uncommitted changes (Commit first).
   */
  import { CloudDownload, X } from 'lucide-svelte';
  import { app, closeAllDialogs } from './stores.svelte';
  import { syncState, dismissNotice, openConflicts, runSync } from './git-sync.svelte';
  import { newCommitsText, shownSubjects } from './git-sync';

  const vaults = $derived([...new Set([...Object.keys(syncState.remote), ...Object.keys(syncState.outcome)])]);

  function vaultName(id: string): string {
    return app.vaults.find((v) => v.id === id)?.name ?? '';
  }

  function commitFirst(vaultId: string) {
    dismissNotice(vaultId);
    closeAllDialogs();
    app.showCommitDialog = true;
  }
</script>

{#if vaults.length > 0}
  <div class="notices" aria-live="polite">
    {#each vaults as vaultId (vaultId)}
      {@const remote = syncState.remote[vaultId]}
      {@const outcome = syncState.outcome[vaultId]}
      {@const running = syncState.running === vaultId}
      {@const other = vaultId !== app.activeVaultId}
      <div class="notice" role="status" data-testid="remote-notice" data-vault={vaultId}>
        <div class="head">
          <CloudDownload size={16} />
          <span class="title">
            {#if other}<span class="vault">{vaultName(vaultId)}:</span>{/if}
            {#if running}
              Syncing…
            {:else if remote}
              <span data-testid="remote-notice-count" data-count={remote.count}>{newCommitsText(remote.count)}</span> on {remote.branch}
            {:else}
              Sync
            {/if}
          </span>
          <button type="button" class="close" title="Later" aria-label="Later" data-testid="remote-later" onclick={() => dismissNotice(vaultId)} disabled={running}>
            <X size={14} />
          </button>
        </div>

        {#if remote && !running}
          {@const shown = shownSubjects(remote)}
          <ul class="subjects" data-testid="remote-notice-subjects">
            {#each shown.subjects as subject, i (i)}<li>{subject}</li>{/each}
            {#if shown.more > 0}<li class="more">and {shown.more} more</li>{/if}
          </ul>
        {/if}

        {#if outcome && !running}
          <div class="outcome" class:error={outcome.kind === 'error' || outcome.kind === 'uncommitted'} data-testid="sync-outcome" data-kind={outcome.kind}>{outcome.text}</div>
        {/if}

        <div class="actions">
          {#if outcome?.kind === 'conflicts' && !running}
            <button type="button" class="primary-btn" data-testid="sync-resolve" onclick={() => openConflicts(vaultId)}>Resolve conflicts</button>
          {:else if outcome?.kind === 'uncommitted' && !running && !other}
            <button type="button" class="primary-btn" data-testid="sync-commit-first" onclick={() => commitFirst(vaultId)}>Commit first…</button>
          {:else if (remote || outcome?.kind === 'error') && !running}
            <button type="button" class="primary-btn" data-testid="remote-sync" onclick={() => runSync(vaultId)} disabled={syncState.running !== null}>
              {outcome?.kind === 'error' ? 'Try again' : 'Sync'}
            </button>
          {/if}
        </div>
      </div>
    {/each}
  </div>
{/if}

<style>
  .notices {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: 900;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    width: min(360px, calc(100vw - 32px));
  }
  .notice {
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg, 12px);
    box-shadow: 0 6px 24px rgba(0, 0, 0, 0.18);
    padding: 0.65rem 0.75rem;
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    font-size: 0.85rem;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    color: var(--fg);
  }
  .title {
    flex: 1;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .vault {
    color: var(--muted-foreground);
    margin-right: 0.25rem;
  }
  .close {
    display: flex;
    background: none;
    border: none;
    color: var(--muted-foreground);
    cursor: pointer;
    padding: 0.2rem;
    border-radius: var(--radius, 8px);
  }
  .close:hover {
    background: var(--accent-hover);
  }
  .subjects {
    margin: 0;
    padding-left: 1.1rem;
    color: var(--muted-foreground);
    max-height: 8rem;
    overflow-y: auto;
  }
  .subjects li {
    overflow-wrap: anywhere;
  }
  .more {
    list-style: none;
    margin-left: -1.1rem;
    font-style: italic;
  }
  .outcome {
    color: var(--muted-foreground);
    overflow-wrap: anywhere;
  }
  .outcome.error {
    color: #ef4444;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
  .actions:empty {
    display: none;
  }
  .primary-btn {
    padding: 0.35rem 0.9rem;
    border: none;
    border-radius: var(--radius, 8px);
    background: var(--primary);
    color: var(--primary-foreground);
    cursor: pointer;
    font: inherit;
    font-size: 0.85rem;
  }
  .primary-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
