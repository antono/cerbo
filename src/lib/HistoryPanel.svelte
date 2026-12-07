<script lang="ts">
  /**
   * The History sub-panel: the commits that changed the open page, newest
   * first, from the vault's git history (cerboid's `git_log` for the page's
   * uuid). Uncommitted changes of the page show on top. Clicking a commit
   * shows what it changed in the page as a diff.
   *
   * Loads only while visible (design D3 of `add-right-panel-tabs`) and again
   * when the page changes or the git status does (a commit, a sync).
   */
  import { invoke } from '@tauri-apps/api/core';
  import { ChevronDown, ChevronRight, GitCommitHorizontal } from 'lucide-svelte';
  import { app } from './stores.svelte';
  import { gitState } from './git.svelte';
  import { errorText } from './git-status';
  import {
    diffLines,
    diffStat,
    entryRename,
    entryWho,
    whenText,
    type CommitShow,
    type LogEntry,
  } from './vault-info';

  let { uuid, visible = true }: { uuid: string; visible?: boolean } = $props();

  const LIMIT = 200;

  /** `null`: not loaded; `'none'`: the vault is not git-backed. */
  let entries = $state<LogEntry[] | 'none' | null>(null);
  let error = $state('');
  let loading = $state(false);
  let loadedKey = '';
  let loadedPage = '';
  let now = $state(Date.now());

  /** Commit id → its page diff (`null` while loading, a string on error). */
  let diffs = $state<Record<string, { diff: string } | string | null>>({});
  let open = $state<Record<string, boolean>>({});

  // What, changing, means the list may differ: the page, the vault, and the
  // repository's state as the git status shows it (a commit changes the
  // change count, a sync ahead/behind).
  let key = $derived.by(() => {
    const s = gitState.vaultId === app.activeVaultId ? gitState.status : null;
    const state = s ? [s.branch, s.ahead, s.behind, s.objects.length, s.files.length].join(':') : '';
    return `${app.activeVaultId}|${uuid}|${state}`;
  });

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
      diffs = {};
      open = {};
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

  async function toggle(entry: LogEntry) {
    open[entry.commit] = !open[entry.commit];
    if (!open[entry.commit] || entry.commit in diffs || !app.activeVaultId) return;
    diffs[entry.commit] = null;
    try {
      const show = await invoke<CommitShow>('git_show', { vaultId: app.activeVaultId, commit: entry.commit });
      const page = show.pages.find((p) => p.uuid.toLowerCase() === uuid.toLowerCase());
      diffs[entry.commit] = { diff: page?.diff ?? '' };
    } catch (e) {
      diffs[entry.commit] = errorText(e);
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
        <p class="empty" data-testid="history-empty">No commits have changed this page yet.</p>
      {:else}
        <ol class="history-list" data-testid="history-list">
          {#each entries as entry (entry.commit)}
            {@const rename = entryRename(entry, uuid)}
            {@const d = diffs[entry.commit]}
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
                  {#if entry.body}<p class="body">{entry.body}</p>{/if}
                  {#if d === null || d === undefined}
                    <p class="empty">Loading diff…</p>
                  {:else if typeof d === 'string'}
                    <p class="error">{d}</p>
                  {:else if d.diff === ''}
                    <p class="empty">The page text did not change in this commit.</p>
                  {:else}
                    {@const stat = diffStat(d.diff)}
                    <div class="stat"><span class="add">+{stat.added}</span> <span class="del">−{stat.removed}</span></div>
                    <pre class="diff" data-testid="history-diff">{#each diffLines(d.diff) as line, i (i)}<span class="line {line.kind}">{line.text}
</span>{/each}</pre>
                  {/if}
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

  .stat {
    font-family: ui-monospace, monospace;
    margin-bottom: 0.25rem;
  }

  .add {
    color: #16a34a;
  }

  .del {
    color: #dc2626;
  }

  .diff {
    margin: 0;
    padding: 0.25rem 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    font-family: ui-monospace, monospace;
    font-size: 0.7rem;
    line-height: 1.45;
    overflow-x: auto;
    max-height: 24rem;
    user-select: text;
  }

  .line {
    display: block;
    padding: 0 0.4rem;
    white-space: pre;
  }

  .line.add {
    background: rgba(22, 163, 74, 0.12);
  }

  .line.del {
    background: rgba(220, 38, 38, 0.12);
  }

  .line.hunk {
    color: var(--muted-foreground);
    background: var(--accent);
  }
</style>
