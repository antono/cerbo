<script lang="ts">
  /**
   * The Trash button in the toolbar, next to the git indicator (change
   * `add-vault-history`, spec `trash-view`): how many objects the vault trash
   * holds, in every vault. A click shows the trash in the main area.
   */
  import { onMount } from 'svelte';
  import { Trash2 } from 'lucide-svelte';
  import { app, toggleMainView } from './stores.svelte';
  import { gitState } from './git.svelte';
  import { refreshTrash, trashState } from './trash.svelte';
  import { trashCountText } from './vault-history';

  let count = $derived(trashState.vaultId === app.activeVaultId ? trashState.entries.length : 0);
  let shown = $derived(app.mainView === 'trash');
  let title = $derived(trashCountText(count));

  // The open vault changed.
  $effect(() => {
    void refreshTrash(app.activeVaultId);
  });

  // The object lists changed (a delete, a restore, a discard, an import), or
  // the repository did (a sync may bring or take trash entries).
  let settle: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    void app.pages;
    void app.treeObjects;
    void gitState.status?.head;
    clearTimeout(settle);
    settle = setTimeout(() => void refreshTrash(app.activeVaultId), 300);
  });

  onMount(() => {
    const onFocus = () => void refreshTrash(app.activeVaultId);
    window.addEventListener('focus', onFocus);
    return () => {
      clearTimeout(settle);
      window.removeEventListener('focus', onFocus);
    };
  });
</script>

<button
  class="trash-indicator"
  class:shown
  data-testid="trash-button"
  data-count={count}
  {title}
  aria-label={title}
  aria-pressed={shown}
  onclick={() => toggleMainView('trash')}
>
  <Trash2 size={14} />
  {#if count > 0}<span class="count" data-testid="trash-count">{count}</span>{/if}
</button>

<style>
  .trash-indicator {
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

  .trash-indicator:hover,
  .trash-indicator:focus-visible,
  .trash-indicator.shown {
    background: var(--accent-hover);
    color: var(--fg);
    outline: none;
  }

  /* A quiet count: the trash is not a call to act, unlike uncommitted changes. */
  .count {
    min-width: 1.1rem;
    padding: 0 0.3rem;
    border-radius: 999px;
    background: var(--accent);
    color: var(--fg);
    font-weight: 600;
    text-align: center;
    line-height: 1.1rem;
  }

  @media (pointer: coarse), (any-pointer: coarse) and (max-width: 768px) {
    .trash-indicator {
      height: var(--tap-target);
      padding: 0 0.6rem;
    }
  }
</style>
