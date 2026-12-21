<script lang="ts">
  /**
   * The History sub-panel: the commits that changed the open object, newest
   * first, from the vault's git history (cerboid's `git_log` for its uuid).
   * Uncommitted changes of the object show on top. Opening a commit shows its
   * description, Preview when the object's type can be diffed (what the
   * commit changed in its text files, as a word diff in the main area; spec
   * `object-types`) and Restore (all of the object as the commit left it,
   * committed as a new commit on top).
   *
   * Loads only while visible (design D3 of `add-right-panel-tabs`) and again
   * when the object changes or the git status does (a commit, a sync).
   */
  import { invoke } from '@tauri-apps/api/core';
  import { ChevronDown, ChevronRight, Eye, GitCommitHorizontal, History } from 'lucide-svelte';
  import * as Dialog from '#lib/components/ui/dialog/index.js';
  import { Button } from '#lib/components/ui/button/index.js';
  import { app, openCerboObject, openDiff, objectTypeOf, runEditorLeaveHooks } from './stores.svelte';
  import { isDiffable, typeLabel, type DiffFile } from './object-types';
  import { gitState, refreshGitStatus } from './git.svelte';
  import { errorText } from './git-status';
  import { entryRename, entryWho, whenText, type LogEntry } from './vault-info';

  let { uuid, visible = true }: { uuid: string; visible?: boolean } = $props();

  const LIMIT = 200;

  /** `null`: not loaded; `'none'`: the vault is not git-backed. */
  let entries = $state<LogEntry[] | 'none' | null>(null);
  let error = $state('');
  let loading = $state(false);
  let loadedKey = '';
  let loadedPage = '';
  let now = $state(Date.now());

  let open = $state<Record<string, boolean>>({});
  /** The commit whose Preview or Restore runs, and what it is doing. */
  let busy = $state<{ commit: string; what: 'preview' | 'restore' } | null>(null);
  /** Commit id → why its Preview or Restore failed. */
  let failures = $state<Record<string, string>>({});
  /** The entry whose Restore waits for the person to confirm. */
  let confirming = $state<LogEntry | null>(null);

  // What, changing, means the list may differ: the object, the vault, and the
  // repository's state as the git status shows it (a commit moves HEAD, a
  // sync ahead/behind).
  let key = $derived.by(() => {
    const s = gitState.vaultId === app.activeVaultId ? gitState.status : null;
    const state = s ? [s.head, s.branch, s.ahead, s.behind, s.objects.length, s.files.length].join(':') : '';
    return `${app.activeVaultId}|${uuid}|${state}`;
  });

  /** Whether the object's type can be shown as a diff: Preview is offered only then. */
  let diffable = $derived(isDiffable(objectTypeOf(uuid)));
  /** What the object is, in the panel's sentences: "note", "database". */
  let what = $derived(typeLabel(objectTypeOf(uuid)).toLowerCase() || 'object');

  let uncommitted = $derived.by(() => {
    const s = gitState.vaultId === app.activeVaultId ? gitState.status : null;
    return s?.objects.find((o) => o.uuid.toLowerCase() === uuid.toLowerCase()) ?? null;
  });

  $effect(() => {
    if (!visible || !uuid || !app.activeVaultId) return;
    const k = key;
    if (k === loadedKey) return;
    const page = `${app.activeVaultId}|${uuid}`;
    loadedKey = k;
    if (page !== loadedPage) {
      loadedPage = page;
      entries = null;
      open = {};
      failures = {};
    }
    void load(app.activeVaultId, uuid, k);
  });

  async function load(vaultId: string, object: string, k: string) {
    loading = true;
    error = '';
    try {
      const answer = await invoke<LogEntry[] | null>('git_log', { vaultId, object, limit: LIMIT });
      if (k !== loadedKey) return;
      entries = answer === null ? 'none' : answer;
      now = Date.now();
    } catch (e) {
      if (k === loadedKey) error = errorText(e);
    } finally {
      if (k === loadedKey) loading = false;
    }
  }

  function toggle(entry: LogEntry) {
    open[entry.commit] = !open[entry.commit];
  }

  const short = (commit: string) => commit.slice(0, 7);

  /** Show what `entry` changed in the object's text files, in the main area. */
  async function preview(entry: LogEntry) {
    const vaultId = app.activeVaultId;
    if (!vaultId || busy) return;
    busy = { commit: entry.commit, what: 'preview' };
    delete failures[entry.commit];
    try {
      const v = await invoke<{ diffable: boolean; files: DiffFile[] }>('git_object_versions', {
        vaultId,
        object: uuid,
        commit: entry.commit,
      });
      const title = `Changes in ${short(entry.commit)}${entry.subject ? ` · ${entry.subject}` : ''}`;
      await openDiff(uuid, v.files, title);
    } catch (e) {
      failures[entry.commit] = errorText(e);
    } finally {
      busy = null;
    }
  }

  /**
   * Restore `entry`'s version: edits still waiting for their save are saved
   * first; when the object then has uncommitted changes, the person confirms.
   */
  async function askRestore(entry: LogEntry) {
    const vaultId = app.activeVaultId;
    if (!vaultId || busy) return;
    await runEditorLeaveHooks();
    await refreshGitStatus(vaultId);
    if (uncommitted) confirming = entry;
    else await restore(entry);
  }

  async function restore(entry: LogEntry) {
    confirming = null;
    const vaultId = app.activeVaultId;
    if (!vaultId || busy) return;
    busy = { commit: entry.commit, what: 'restore' };
    delete failures[entry.commit];
    try {
      await invoke('git_restore', { vaultId, object: uuid, commit: entry.commit });
      // The object shows as restored; the new commit heads the list.
      await openCerboObject(uuid);
      await refreshGitStatus(vaultId);
    } catch (e) {
      failures[entry.commit] = errorText(e);
    } finally {
      busy = null;
    }
  }

  function changesText(entry: LogEntry): string {
    return (entry.changes ?? []).join(', ');
  }
</script>

<div class="history-panel" data-testid="history-panel">
  <div class="panel-content">
    <h3 class="panel-title">History</h3>

    {#if entries === 'none'}
      <p class="empty" data-testid="history-no-git">This vault is not in git, so it keeps no history.</p>
    {:else if error}
      <p class="error" role="alert">{error}</p>
    {:else if entries === null}
      <p class="empty">{loading ? 'Loading…' : ''}</p>
    {:else}
      {#if uncommitted}
        <div class="uncommitted" data-testid="history-uncommitted">
          <span class="dot" aria-hidden="true"></span>
          <span>Uncommitted: {(uncommitted.changes ?? ['changed']).join(', ')}</span>
        </div>
      {/if}
      {#if entries.length === 0}
        <p class="empty" data-testid="history-empty">No commits have changed this {what} yet.</p>
      {:else}
        <ol class="history-list" data-testid="history-list">
          {#each entries as entry (entry.commit)}
            {@const rename = entryRename(entry, uuid)}
            <li class="entry" data-testid="history-entry" data-commit={entry.commit}>
              <button
                class="entry-head"
                aria-expanded={!!open[entry.commit]}
                onclick={() => toggle(entry)}
                title={`${entry.commit.slice(0, 7)} · ${entry.date}`}
              >
                <span class="chevron" aria-hidden="true">
                  {#if open[entry.commit]}<ChevronDown size={14} />{:else}<ChevronRight size={14} />{/if}
                </span>
                <span class="entry-text">
                  <span class="subject">{entry.subject || '(no message)'}</span>
                  <span class="meta">
                    {entryWho(entry, uuid)} · {whenText(entry.time, now)}
                    {#if changesText(entry)}· {changesText(entry)}{/if}
                  </span>
                  {#if rename}<span class="meta rename">{rename}</span>{/if}
                </span>
              </button>
              {#if open[entry.commit]}
                <div class="entry-body">
                  <div class="commit-id"><GitCommitHorizontal size={12} /> {entry.commit.slice(0, 10)}</div>
                  {#if entry.body}<p class="body" data-testid="history-body">{entry.body}</p>{/if}
                  <div class="actions">
                    {#if diffable}
                      <Button
                        variant="outline"
                        size="sm"
                        data-testid="history-preview"
                        disabled={busy !== null}
                        onclick={() => preview(entry)}
                      >
                        <Eye size={14} />
                        {busy?.commit === entry.commit && busy.what === 'preview' ? 'Opening…' : 'Preview'}
                      </Button>
                    {/if}
                    <Button
                      variant="outline"
                      size="sm"
                      data-testid="history-restore"
                      disabled={busy !== null}
                      onclick={() => askRestore(entry)}
                    >
                      <History size={14} />
                      {busy?.commit === entry.commit && busy.what === 'restore' ? 'Restoring…' : 'Restore'}
                    </Button>
                  </div>
                  {#if failures[entry.commit]}<p class="error" role="alert">{failures[entry.commit]}</p>{/if}
                </div>
              {/if}
            </li>
          {/each}
        </ol>
        {#if entries.length >= LIMIT}
          <p class="empty">Showing the latest {LIMIT} commits.</p>
        {/if}
      {/if}
    {/if}
  </div>
</div>

<Dialog.Root open={confirming !== null} onOpenChange={(o) => !o && (confirming = null)}>
  <Dialog.Content data-testid="history-restore-confirm" class="restore-confirm">
    <div class="restore-body" data-testid="history-restore-body">
    <Dialog.Header>
      <Dialog.Title>Restore this version?</Dialog.Title>
      <Dialog.Description>
        The {what} has uncommitted changes. Restoring {confirming ? short(confirming.commit) : ''} replaces them with
        the {what} as that commit left it, and commits it as a new commit. Committed history stays.
      </Dialog.Description>
    </Dialog.Header>
    <Dialog.Footer>
      <Button variant="outline" data-testid="history-restore-cancel" onclick={() => (confirming = null)}>Cancel</Button>
      <Button
        variant="destructive"
        data-testid="history-restore-confirm-button"
        onclick={() => confirming && restore(confirming)}
      >
        Replace and restore
      </Button>
    </Dialog.Footer>
    </div>
  </Dialog.Content>
</Dialog.Root>

<style>
  .history-panel {
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .panel-content {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 1rem;
  }

  .panel-title {
    margin: 0 0 0.5rem;
    font-size: 0.7rem;
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--muted-foreground);
  }

  .empty {
    margin: 0;
    color: var(--muted-foreground);
    font-size: 0.8125rem;
    font-style: italic;
  }

  .error {
    margin: 0;
    color: #dc2626;
    font-size: 0.8125rem;
  }

  .uncommitted {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.35rem 0.6rem;
    margin-bottom: 0.25rem;
    font-size: 0.8125rem;
    color: var(--fg);
  }

  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #f59e0b;
    flex-shrink: 0;
  }

  .history-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.125rem;
  }

  .entry-head {
    display: flex;
    align-items: flex-start;
    gap: 0.25rem;
    width: 100%;
    padding: 0.35rem 0.4rem;
    background: none;
    border: none;
    border-radius: var(--radius);
    text-align: left;
    color: var(--fg);
    cursor: pointer;
    transition: background 0.15s;
  }

  .entry-head:hover,
  .entry-head:focus-visible {
    background: var(--accent-hover);
    outline: none;
  }

  .chevron {
    display: flex;
    padding-top: 0.15rem;
    color: var(--muted-foreground);
    flex-shrink: 0;
  }

  .entry-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .subject {
    font-size: 0.8125rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    font-size: 0.72rem;
    color: var(--muted-foreground);
  }

  .entry-body {
    padding: 0.25rem 0.4rem 0.5rem 1.5rem;
    font-size: 0.75rem;
  }

  .commit-id {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    font-family: ui-monospace, monospace;
    color: var(--muted-foreground);
    margin-bottom: 0.25rem;
    user-select: text;
  }

  .body {
    margin: 0 0 0.4rem;
    white-space: pre-wrap;
    color: var(--fg);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
    margin-top: 0.25rem;
  }

  :global(.restore-confirm) {
    max-height: calc(100dvh - 2rem);
    overflow-y: auto;
  }

  .restore-body {
    display: grid;
    gap: 1rem;
  }
</style>
