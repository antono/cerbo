<script lang="ts">
  /**
   * The vault history, in the main area in place of the editor or viewer
   * (change `add-vault-history`, spec `vault-history-view`): the objects with
   * uncommitted changes on top — each with View diff (what differs from the
   * last commit, as a word diff) and Discard changes (back to the last
   * commit, after a confirmation) — then the vault's commits, newest first.
   * An opened commit shows its description and the objects it changed, with
   * Preview for those whose text it changed.
   *
   * The uncommitted objects are the git status the toolbar indicator keeps
   * current; the commits load again when HEAD moves.
   */
  import { invoke } from '@tauri-apps/api/core';
  import { ChevronDown, ChevronRight, Eye, GitCommitHorizontal, History, Undo2, X } from 'lucide-svelte';
  import * as Dialog from '#lib/components/ui/dialog/index.js';
  import { Button } from '#lib/components/ui/button/index.js';
  import ObjectRow from './ObjectRow.svelte';
  import {
    app,
    canOpenObject,
    closeMainView,
    openCerboObject,
    openHistoryDiff,
    refreshAfterObjectChange,
    runEditorLeaveHooks,
  } from './stores.svelte';
  import type { DiffFile } from './object-types';
  import { gitState, refreshGitStatus } from './git.svelte';
  import { errorText, type GitObjectStatus } from './git-status';
  import { refreshTrash } from './trash.svelte';
  import { entryWho, whenText, type LogEntry } from './vault-info';
  import {
    canDiscard,
    canPreview,
    canViewDiff,
    changesText,
    discardPlan,
    HISTORY_PAGE,
    kindLabel,
    mayHaveMore,
    nextLimit,
  } from './vault-history';

  /** One commit as `git_show` answers, as far as the view reads it. */
  interface CommitShow {
    commit: string;
    objects: GitObjectStatus[];
    files: { path: string; change: string }[];
  }

  let status = $derived(gitState.vaultId === app.activeVaultId ? gitState.status : null);
  let objects = $derived(status?.objects ?? []);
  let files = $derived((status?.files ?? []) as { path?: string; change?: string }[]);

  let entries = $state<LogEntry[] | null>(null);
  let limit = $state(HISTORY_PAGE);
  let loading = $state(false);
  let error = $state('');
  let loadedKey = '';
  let now = $state(Date.now());

  /** Commit id → what it changed, once opened. */
  let shows = $state<Record<string, CommitShow | 'loading'>>({});
  /** What runs: a diff or a discard of an object, or a preview in a commit. */
  let busy = $state<string | null>(null);
  /** Row key → why its action failed. */
  let failures = $state<Record<string, string>>({});
  /** The object whose Discard waits for the person to confirm. */
  let confirming = $state<GitObjectStatus | null>(null);
  let plan = $derived(confirming ? discardPlan(confirming) : null);

  const short = (commit: string) => commit.slice(0, 7);

  // The commits: again when the vault, HEAD or the asked length changes.
  let key = $derived(`${app.activeVaultId}|${status?.head ?? ''}|${status?.branch ?? ''}|${limit}`);
  $effect(() => {
    const vaultId = app.activeVaultId;
    const k = key;
    if (!vaultId || !status || k === loadedKey) return;
    loadedKey = k;
    void load(vaultId, limit, k);
  });

  // The open commit comes back after a diff covered the view.
  $effect(() => {
    const commit = app.historyCommit;
    if (commit && !shows[commit]) void show(commit);
  });

  async function load(vaultId: string, count: number, k: string) {
    loading = true;
    error = '';
    try {
      const answer = await invoke<LogEntry[] | null>('git_log', { vaultId, limit: count });
      if (k !== loadedKey) return;
      entries = answer ?? [];
      now = Date.now();
    } catch (e) {
      if (k === loadedKey) error = errorText(e);
    } finally {
      if (k === loadedKey) loading = false;
    }
  }

  async function show(commit: string) {
    const vaultId = app.activeVaultId;
    if (!vaultId) return;
    shows[commit] = 'loading';
    try {
      shows[commit] = await invoke<CommitShow>('git_show', { vaultId, commit });
    } catch (e) {
      delete shows[commit];
      failures[commit] = errorText(e);
    }
  }

  function toggle(entry: LogEntry) {
    delete failures[entry.commit];
    app.historyCommit = app.historyCommit === entry.commit ? null : entry.commit;
  }

  /** What differs from the last commit in `object`, in the main area. */
  async function viewDiff(object: GitObjectStatus) {
    const vaultId = app.activeVaultId;
    if (!vaultId || busy) return;
    busy = `diff:${object.uuid}`;
    delete failures[object.uuid];
    try {
      // Edits still waiting for their save are saved first, so the diff
      // shows what the person sees.
      await runEditorLeaveHooks();
      const v = await invoke<{ diffable: boolean; files: DiffFile[] }>('git_object_versions', { vaultId, object: object.uuid });
      openHistoryDiff(object.uuid, v.files, `Uncommitted changes · ${object.title || kindLabel(object.kind)}`);
    } catch (e) {
      failures[object.uuid] = errorText(e);
    } finally {
      busy = null;
    }
  }

  /** What `entry` changed in `object`, in the main area. */
  async function preview(entry: LogEntry, object: GitObjectStatus) {
    const vaultId = app.activeVaultId;
    if (!vaultId || busy) return;
    const row = `${entry.commit}:${object.uuid}`;
    busy = `preview:${row}`;
    delete failures[row];
    try {
      const v = await invoke<{ diffable: boolean; files: DiffFile[] }>('git_object_versions', {
        vaultId,
        object: object.uuid,
        commit: entry.commit,
      });
      openHistoryDiff(object.uuid, v.files, `${object.title || kindLabel(object.kind)} in ${short(entry.commit)}${entry.subject ? ` · ${entry.subject}` : ''}`);
    } catch (e) {
      failures[row] = errorText(e);
    } finally {
      busy = null;
    }
  }

  async function discard(object: GitObjectStatus) {
    confirming = null;
    const vaultId = app.activeVaultId;
    if (!vaultId || busy) return;
    busy = `discard:${object.uuid}`;
    delete failures[object.uuid];
    try {
      // A save still waiting would land after the discard and bring the
      // edit back: it lands first, and is discarded with the rest.
      await runEditorLeaveHooks();
      await invoke('git_discard', { vaultId, object: object.uuid });
      await refreshAfterObjectChange(object.uuid);
      await Promise.all([refreshGitStatus(vaultId), refreshTrash(vaultId)]);
    } catch (e) {
      failures[object.uuid] = errorText(e);
    } finally {
      busy = null;
    }
  }
</script>

<div class="vault-history" data-testid="vault-history">
  <div class="bar" role="toolbar" aria-label="Vault history">
    <span class="label"><History size={14} /> Vault history</span>
    <Button variant="outline" size="sm" data-testid="vault-history-close" onclick={closeMainView}>
      <X size={14} />
      Close
    </Button>
  </div>

  <div class="scroll" data-testid="vault-history-scroll">
    <section data-testid="vault-history-uncommitted">
      <h3 class="section-title">Uncommitted changes</h3>
      {#if objects.length === 0 && files.length === 0}
        <p class="empty" data-testid="vault-history-clean">No uncommitted changes.</p>
      {:else}
        <ul class="rows">
          {#each objects as object (object.uuid)}
            <ObjectRow
              kind={kindLabel(object.kind)}
              title={object.title ?? ''}
              note={changesText(object)}
              data-testid="vault-history-object"
              data-uuid={object.uuid}
              data-changes={changesText(object)}
            >
              {#if canViewDiff(object)}
                <Button variant="outline" size="sm" data-testid="vault-history-diff" disabled={busy !== null} onclick={() => viewDiff(object)}>
                  <Eye size={14} />
                  {busy === `diff:${object.uuid}` ? 'Opening…' : 'View diff'}
                </Button>
              {/if}
              {#if canDiscard(object)}
                <Button variant="outline" size="sm" data-testid="vault-history-discard" disabled={busy !== null} onclick={() => (confirming = object)}>
                  <Undo2 size={14} />
                  {busy === `discard:${object.uuid}` ? 'Discarding…' : 'Discard changes'}
                </Button>
              {/if}
              {#if failures[object.uuid]}<p class="error" role="alert" data-testid="vault-history-error">{failures[object.uuid]}</p>{/if}
            </ObjectRow>
          {/each}
          {#each files as file (file.path)}
            <ObjectRow kind="File" title={file.path ?? ''} note={file.change ?? 'changed'} path data-testid="vault-history-file" />
          {/each}
        </ul>
      {/if}
    </section>

    <section data-testid="vault-history-commits">
      <h3 class="section-title">Commits</h3>
      {#if error}
        <p class="error" role="alert">{error}</p>
      {:else if entries === null}
        <p class="empty">{loading ? 'Loading…' : ''}</p>
      {:else if entries.length === 0}
        <p class="empty" data-testid="vault-history-no-commits">No commits yet.</p>
      {:else}
        <ol class="commits" data-testid="vault-history-list">
          {#each entries as entry (entry.commit)}
            {@const opened = app.historyCommit === entry.commit}
            {@const shown = shows[entry.commit]}
            <li class="entry" data-testid="vault-history-commit" data-commit={entry.commit}>
              <button class="entry-head" aria-expanded={opened} onclick={() => toggle(entry)} title={`${short(entry.commit)} · ${entry.date}`}>
                <span class="chevron" aria-hidden="true">
                  {#if opened}<ChevronDown size={14} />{:else}<ChevronRight size={14} />{/if}
                </span>
                <span class="entry-text">
                  <span class="subject" data-testid="vault-history-subject">{entry.subject || '(no message)'}</span>
                  <span class="meta">{entryWho(entry, '')} · {whenText(entry.time, now)}</span>
                </span>
              </button>
              {#if opened}
                <div class="entry-body" data-testid="vault-history-commit-body">
                  <div class="commit-id"><GitCommitHorizontal size={12} /> {entry.commit.slice(0, 10)}</div>
                  {#if entry.body}<p class="body">{entry.body}</p>{/if}
                  {#if failures[entry.commit]}
                    <p class="error" role="alert">{failures[entry.commit]}</p>
                  {:else if !shown || shown === 'loading'}
                    <p class="empty">Loading…</p>
                  {:else if shown.objects.length === 0 && shown.files.length === 0}
                    <p class="empty">This commit changed no vault objects.</p>
                  {:else}
                    <ul class="rows">
                      {#each shown.objects as object (object.uuid)}
                        {@const row = `${entry.commit}:${object.uuid}`}
                        <ObjectRow
                          kind={kindLabel(object.kind)}
                          title={object.title ?? ''}
                          note={changesText(object)}
                          onOpen={canOpenObject(object.uuid) ? () => openCerboObject(object.uuid) : undefined}
                          data-testid="vault-history-commit-object"
                          data-uuid={object.uuid}
                        >
                          {#if canPreview(object)}
                            <Button variant="outline" size="sm" data-testid="vault-history-preview" disabled={busy !== null} onclick={() => preview(entry, object)}>
                              <Eye size={14} />
                              {busy === `preview:${row}` ? 'Opening…' : 'Preview'}
                            </Button>
                          {/if}
                          {#if failures[row]}<p class="error" role="alert">{failures[row]}</p>{/if}
                        </ObjectRow>
                      {/each}
                      {#each shown.files as file (file.path)}
                        <ObjectRow kind="File" title={file.path} note={file.change} path />
                      {/each}
                    </ul>
                  {/if}
                </div>
              {/if}
            </li>
          {/each}
        </ol>
        {#if mayHaveMore(entries.length, limit)}
          <div class="more">
            <Button variant="outline" size="sm" data-testid="vault-history-more" disabled={loading} onclick={() => (limit = nextLimit(limit))}>
              {loading ? 'Loading…' : 'Show more'}
            </Button>
          </div>
        {/if}
      {/if}
    </section>
  </div>
</div>

<Dialog.Root open={confirming !== null} onOpenChange={(o) => !o && (confirming = null)}>
  <Dialog.Content data-testid="vault-history-discard-confirm" class="main-view-confirm">
    <div class="confirm-body" data-testid="vault-history-discard-body">
      <Dialog.Header>
        <Dialog.Title>Discard changes to “{confirming?.title || 'this object'}”?</Dialog.Title>
        <Dialog.Description data-testid="vault-history-discard-text">{plan?.text}</Dialog.Description>
      </Dialog.Header>
      <Dialog.Footer>
        <Button variant="outline" data-testid="vault-history-discard-cancel" onclick={() => (confirming = null)}>Cancel</Button>
        <Button variant="destructive" data-testid="vault-history-discard-yes" onclick={() => confirming && discard(confirming)}>
          {plan?.button}
        </Button>
      </Dialog.Footer>
    </div>
  </Dialog.Content>
</Dialog.Root>

<style>
  .vault-history {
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

  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 1rem;
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
  }

  section {
    width: 100%;
    max-width: 52rem;
    margin: 0 auto;
  }

  .section-title {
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
    margin: 0.25rem 0 0;
    width: 100%;
    color: var(--danger);
    font-size: 0.8125rem;
  }

  .rows,
  .commits {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }

  .entry-head {
    display: flex;
    align-items: flex-start;
    gap: 0.25rem;
    width: 100%;
    padding: 0.4rem;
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
    padding: 0.25rem 0.4rem 0.6rem 1.5rem;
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
    user-select: text;
  }

  .more {
    display: flex;
    justify-content: center;
    padding-top: 0.75rem;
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
