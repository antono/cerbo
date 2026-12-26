<script lang="ts">
  /**
   * The vault trash, in the main area in place of the editor or viewer
   * (change `add-vault-history`, spec `trash-view`): the deleted objects,
   * newest first, each with Restore, and Empty trash, which removes them all
   * for good after a confirmation.
   */
  import { invoke } from '@tauri-apps/api/core';
  import { RotateCcw, Trash2, X } from 'lucide-svelte';
  import * as Dialog from '#lib/components/ui/dialog/index.js';
  import { Button } from '#lib/components/ui/button/index.js';
  import ObjectRow from './ObjectRow.svelte';
  import { app, closeMainView, refreshAfterObjectChange, vaultWrite } from './stores.svelte';
  import { gitState, refreshGitStatus } from './git.svelte';
  import { errorText } from './git-status';
  import { refreshTrash, trashState } from './trash.svelte';
  import { whenText } from './vault-info';
  import { deletedTime, emptyTrashText, kindLabel, restorable, trashKey, type TrashEntry } from './vault-history';

  let entries = $derived(trashState.vaultId === app.activeVaultId ? trashState.entries : []);
  let newest = $derived(restorable(entries));
  let gitBacked = $derived(gitState.vaultId === app.activeVaultId && gitState.status !== null);

  let now = $state(Date.now());
  let busy = $state<string | null>(null);
  let error = $state('');
  let confirming = $state(false);

  $effect(() => {
    void entries;
    now = Date.now();
  });

  function when(entry: TrashEntry): string {
    const time = deletedTime(entry.deleted);
    return time === null ? '' : `deleted ${whenText(time, now)}`;
  }

  async function restore(entry: TrashEntry) {
    const vaultId = app.activeVaultId;
    if (!vaultId || busy) return;
    busy = trashKey(entry);
    error = '';
    try {
      await vaultWrite(() => invoke('trash_restore', { uuid: entry.uuid }));
      await refreshAfterObjectChange(entry.uuid);
      await Promise.all([refreshTrash(vaultId), refreshGitStatus(vaultId)]);
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  async function empty() {
    confirming = false;
    const vaultId = app.activeVaultId;
    if (!vaultId || busy) return;
    busy = 'empty';
    error = '';
    try {
      await invoke('trash_empty', { vaultId });
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
      await Promise.all([refreshTrash(vaultId), refreshGitStatus(vaultId)]);
    }
  }
</script>

<div class="trash-view" data-testid="trash-view">
  <div class="bar" role="toolbar" aria-label="Trash">
    <span class="label"><Trash2 size={14} /> Trash</span>
    <div class="bar-actions">
      {#if entries.length > 0}
        <Button variant="outline" size="sm" data-testid="trash-empty" disabled={busy !== null} onclick={() => (confirming = true)}>
          <Trash2 size={14} />
          {busy === 'empty' ? 'Emptying…' : 'Empty trash'}
        </Button>
      {/if}
      <Button variant="outline" size="sm" data-testid="trash-close" onclick={closeMainView}>
        <X size={14} />
        Close
      </Button>
    </div>
  </div>

  <div class="scroll" data-testid="trash-scroll">
    <section>
      {#if error}<p class="error" role="alert" data-testid="trash-error">{error}</p>{/if}
      {#if trashState.error && entries.length === 0}
        <p class="error" role="alert">{trashState.error}</p>
      {:else if entries.length === 0}
        <p class="empty" data-testid="trash-empty-state">The trash is empty.</p>
      {:else}
        <ul class="rows" data-testid="trash-list">
          {#each entries as entry (trashKey(entry))}
            <ObjectRow kind={kindLabel(entry.kind)} title={entry.title} note={when(entry)} data-testid="trash-entry" data-uuid={entry.uuid}>
              {#if newest.has(trashKey(entry))}
                <Button variant="outline" size="sm" data-testid="trash-restore" disabled={busy !== null} onclick={() => restore(entry)}>
                  <RotateCcw size={14} />
                  {busy === trashKey(entry) ? 'Restoring…' : 'Restore'}
                </Button>
              {:else}
                <span class="older" title="Restore brings back the newest copy of an object">older copy</span>
              {/if}
            </ObjectRow>
          {/each}
        </ul>
      {/if}
    </section>
  </div>
</div>

<Dialog.Root open={confirming} onOpenChange={(o) => !o && (confirming = false)}>
  <Dialog.Content data-testid="trash-empty-confirm" class="main-view-confirm">
    <div class="confirm-body" data-testid="trash-empty-body">
      <Dialog.Header>
        <Dialog.Title>Empty the trash?</Dialog.Title>
        <Dialog.Description data-testid="trash-empty-text">{emptyTrashText(entries.length, gitBacked)}</Dialog.Description>
      </Dialog.Header>
      <Dialog.Footer>
        <Button variant="outline" data-testid="trash-empty-cancel" onclick={() => (confirming = false)}>Cancel</Button>
        <Button variant="destructive" data-testid="trash-empty-yes" onclick={empty}>Empty trash</Button>
      </Dialog.Footer>
    </div>
  </Dialog.Content>
</Dialog.Root>

<style>
  .trash-view {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--editor-bg);
  }

  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.5rem 1rem;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .label {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.875rem;
    font-weight: 500;
  }

  .bar-actions {
    display: flex;
    gap: 0.4rem;
  }

  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 1rem;
  }

  section {
    width: 100%;
    max-width: 52rem;
    margin: 0 auto;
  }

  .empty {
    margin: 0;
    color: var(--muted-foreground);
    font-size: 0.8125rem;
    font-style: italic;
  }

  .error {
    margin: 0 0 0.5rem;
    color: var(--danger);
    font-size: 0.8125rem;
  }

  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }

  .older {
    font-size: 0.72rem;
    color: var(--muted-foreground);
  }

  :global(.main-view-confirm) {
    max-height: calc(100dvh - 2rem);
    overflow-y: auto;
  }

  .confirm-body {
    display: grid;
    gap: 1rem;
  }
</style>
