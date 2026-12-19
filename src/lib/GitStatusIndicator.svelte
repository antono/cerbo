<script lang="ts">
  /**
   * The git status indicator in the toolbar (change `add-vault-git`, task
   * 9.1): uncommitted changes, commits ahead of and behind `origin` as last
   * fetched, and when that fetch was (spec `vault-git` "Background fetch",
   * scenario "Offline": a failed fetch shows no dialog, only an older time
   * here). Shown for git-backed vaults only.
   *
   * Change `slim-window-toolbar`: the icon, the change count and ↑/↓, nothing
   * more; the fetch time is in the tooltip. It is the one git control: a
   * click opens the Commit & sync dialog.
   */
  import { onMount } from 'svelte';
  import { GitBranch } from 'lucide-svelte';
  import { app, closeAllDialogs } from './stores.svelte';
  import { gitState, refreshGitStatus } from './git.svelte';
  import { indicatorView } from './git-status';

  /** How often the status is read again while nothing else asks for it. */
  const REFRESH_MS = 15_000;

  let now = $state(Date.now());
  let view = $derived(gitState.status ? indicatorView(gitState.status, now) : null);

  // The open vault changed.
  $effect(() => {
    void refreshGitStatus(app.activeVaultId);
  });

  // A page was saved, or the page list changed (create, rename, move, trash).
  let settle: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const unsaved = app.pageUnsaved;
    void app.pages;
    if (unsaved) return;
    clearTimeout(settle);
    settle = setTimeout(() => void refreshGitStatus(app.activeVaultId), 400);
  });

  onMount(() => {
    const tick = setInterval(() => {
      now = Date.now();
      void refreshGitStatus(app.activeVaultId);
    }, REFRESH_MS);
    const onFocus = () => {
      now = Date.now();
      void refreshGitStatus(app.activeVaultId);
    };
    window.addEventListener('focus', onFocus);
    return () => {
      clearInterval(tick);
      clearTimeout(settle);
      window.removeEventListener('focus', onFocus);
    };
  });

  function open() {
    const next = !app.showCommitDialog;
    closeAllDialogs();
    app.showCommitDialog = next;
  }
</script>

{#if view}
  <button
    class="git-indicator"
    class:dirty={view.count > 0}
    class:pending={view.pending}
    data-testid="git-status"
    data-changes={view.count}
    data-ahead={gitState.status?.ahead ?? ''}
    data-behind={gitState.status?.behind ?? ''}
    data-last-fetch={gitState.status?.last_fetch ?? ''}
    title={view.title}
    aria-label={view.title}
    aria-haspopup="dialog"
    onclick={open}
  >
    <GitBranch size={14} />
    {#if view.count > 0}<span class="count" data-testid="git-status-count">{view.count}</span>{/if}
    {#if view.ahead}<span class="sync">{view.ahead}</span>{/if}
    {#if view.behind}<span class="sync">{view.behind}</span>{/if}
  </button>
{/if}

<style>
  .git-indicator {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    height: 28px;
    padding: 0 0.45rem;
    flex-shrink: 0;
    background: none;
    border: none;
    border-radius: var(--radius);
    color: var(--muted-foreground);
    font: inherit;
    font-size: 0.75rem;
    cursor: pointer;
    white-space: nowrap;
    transition: background 0.15s, color 0.15s;
  }

  .git-indicator:hover,
  .git-indicator:focus-visible {
    background: var(--accent-hover);
    color: var(--fg);
    outline: none;
  }

  .count {
    min-width: 1.1rem;
    padding: 0 0.3rem;
    border-radius: 999px;
    background: var(--primary);
    color: var(--primary-foreground);
    font-weight: 600;
    text-align: center;
    line-height: 1.1rem;
  }

  .sync {
    font-variant-numeric: tabular-nums;
  }

  /* Commits to push or pull: the same accent Sync used to carry. */
  .git-indicator.pending {
    color: var(--primary);
  }

  @media (pointer: coarse), (any-pointer: coarse) and (max-width: 768px) {
    .git-indicator {
      height: var(--tap-target);
      padding: 0 0.6rem;
    }
  }
</style>
