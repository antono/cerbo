<script lang="ts">
  /**
   * The conflict list of a sync that stopped on conflicts (change
   * `add-vault-git`, task 9.4; spec `vault-git` "Conflicts stop sync"): each
   * conflicted object by title and conflict kind, resolved by taking one side
   * or, for a text conflict, by deciding each disputed place in its diff
   * (change `sync-conflict-review`, `ConflictDiff`). The vault's agent can be
   * asked to merge all of them, with a comment; or the whole sync is aborted,
   * which puts the vault back as it was before it. Once the last conflict is
   * resolved the sync goes on by itself: the merge commit is made and pushed.
   * The list is read again every few seconds, so a conflict an agent resolved
   * leaves it.
   */
  import { onMount } from 'svelte';
  import { Bot, GitMerge } from 'lucide-svelte';
  import { app, selectRightPanelTab, showPanelNow } from './stores.svelte';
  import { agentStore } from './agent/store.svelte';
  import {
    abortSync,
    closeConflicts,
    continueSync,
    loadConflicts,
    resolveConflict,
    syncState,
  } from './git-sync.svelte';
  import { agentMergePrompt, conflictKindLabel, resolutionLabels, type Conflict } from './git-sync';
  import { canReview } from './conflict-hunks';
  import ConflictDiff from './ConflictDiff.svelte';

  /** How often the list is read again while it is open. */
  const REFRESH_MS = 3_000;

  const vaultId = $derived(syncState.conflictsVault);
  const list = $derived(syncState.conflicts);
  const open = $derived(list?.conflicts ?? []);
  const working = $derived(syncState.busy || syncState.running !== null);

  /** The comment field of Merge with agent, and whether the agent was asked. */
  let commenting = $state(false);
  let comment = $state('');
  let asked = $state(false);
  let confirmAbort = $state(false);
  let loaded = $state(false);

  const agentReady = $derived(
    vaultId === app.activeVaultId && agentStore.connection.state === 'connected' && agentStore.agent !== null,
  );

  function key(c: Conflict): string {
    return `${c.object}\u0000${c.kind}`;
  }

  async function take(c: Conflict, resolution: 'ours' | 'theirs') {
    if (!vaultId) return;
    await resolveConflict(vaultId, c.object, { resolution }, c.kind);
  }

  async function useText(c: Conflict, content: string) {
    if (!vaultId) return;
    await resolveConflict(vaultId, c.object, { content }, c.kind);
  }

  /** Hand every open conflict to the vault's agent, with the person's comment. */
  async function mergeWithAgent() {
    const conflicts = open;
    if (conflicts.length === 0) return;
    showPanelNow('right');
    selectRightPanelTab('agent');
    const context = conflicts.filter((c) => /^[0-9a-f-]{36}$/i.test(c.object)).map((c) => ({ path: c.object, title: c.title }));
    const sent = await agentStore.send(agentMergePrompt(conflicts, comment), context);
    if (sent) {
      asked = true;
      commenting = false;
      comment = '';
    } else syncState.error = agentStore.error ?? 'The agent could not be asked.';
  }

  async function abort() {
    if (!vaultId) return;
    if (!confirmAbort) {
      confirmAbort = true;
      return;
    }
    confirmAbort = false;
    await abortSync(vaultId);
  }

  async function finish() {
    if (vaultId) await continueSync(vaultId);
  }

  onMount(() => {
    const first = vaultId;
    if (first) void loadConflicts(first).finally(() => (loaded = true));
    const tick = setInterval(() => {
      // A conflict keeps its row, and so its decided places, while it stays open.
      if (vaultId && !working) void loadConflicts(vaultId);
    }, REFRESH_MS);
    function onKey(e: KeyboardEvent) {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        if (commenting) commenting = false;
        else if (confirmAbort) confirmAbort = false;
        else closeConflicts();
      }
    }
    window.addEventListener('keydown', onKey, true);
    return () => {
      clearInterval(tick);
      window.removeEventListener('keydown', onKey, true);
    };
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop" onclick={closeConflicts} role="presentation">
  <div
    class="dialog-modal conflicts-dialog"
    data-testid="conflicts-dialog"
    data-open={open.length}
    data-stopped={list ? 'true' : 'false'}
    onclick={(e) => e.stopPropagation()}
    role="dialog"
    aria-modal="true"
    aria-label="Sync conflicts"
    tabindex="-1"
  >
    <div class="header">
      <GitMerge size={18} />
      <span class="title">Sync conflicts</span>
    </div>

    <div class="body">
      {#if !list}
        {#if loaded || syncState.error}
          <div class="hint" data-testid="conflicts-none">No sync is stopped on conflicts.</div>
        {:else}
          <div class="hint">Loading…</div>
        {/if}
      {:else if list.interrupted}
        <div class="error-msg" role="alert" data-testid="conflicts-interrupted">
          A step of this sync stopped half-way. Abort the sync to put the vault back as it was before it.
        </div>
      {:else if open.length === 0}
        <div class="hint" data-testid="conflicts-all-resolved">
          {syncState.running ? 'Making the merge commit and pushing…' : 'Every conflict is resolved.'}
        </div>
      {:else}
        <p class="hint">
          The remote’s {list.remote_commits === 1 ? 'commit' : `${list.remote_commits} commits`} could not be merged
          into {list.branch} by themselves. Nothing was committed or pushed. Resolve each conflict; the sync then
          goes on.
        </p>
        {#if asked}
          <div class="hint asked" data-testid="conflicts-asked">
            Asked the agent to merge. Each conflict it resolves leaves this list.
          </div>
        {/if}
        <ul class="conflicts">
          {#each open as c (key(c))}
            {@const labels = resolutionLabels(c)}
            <li class="conflict" data-testid="conflict" data-object={c.object} data-kind={c.kind}>
              <div class="row">
                <div class="what">
                  <span class="name" data-testid="conflict-title">{c.title}</span>
                  <span class="kind" data-testid="conflict-kind">{conflictKindLabel(c)}{#if c.properties?.length}: {c.properties.join(', ')}{/if}</span>
                </div>
                <div class="buttons">
                  <button type="button" class="secondary-btn" data-testid="conflict-ours" disabled={working} onclick={() => take(c, 'ours')}>{labels.ours}</button>
                  <button type="button" class="secondary-btn" data-testid="conflict-theirs" disabled={working} onclick={() => take(c, 'theirs')}>{labels.theirs}</button>
                </div>
              </div>
              {#if canReview(c)}
                <ConflictDiff
                  conflict={c}
                  disabled={working}
                  onresolve={(text) => useText(c, text)}
                />
              {/if}
            </li>
          {/each}
        </ul>
      {/if}

      {#if syncState.error}
        <div class="error-msg" role="alert" data-testid="conflicts-error">{syncState.error}</div>
      {/if}
    </div>

    {#if commenting}
      <div class="agent-comment" data-testid="conflicts-agent-comment">
        <label class="field-label" for="conflicts-agent-comment-text">
          Comment for the agent (optional): how should it merge {open.length === 1 ? 'this conflict' : `these ${open.length} conflicts`}?
        </label>
        <!-- svelte-ignore a11y_autofocus -->
        <textarea
          id="conflicts-agent-comment-text"
          data-testid="conflicts-agent-comment-text"
          rows="3"
          placeholder="For example: keep my wording, but take the remote’s new sections."
          bind:value={comment}
          disabled={working}
          autofocus
          onkeydown={(e) => {
            if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) void mergeWithAgent();
          }}
        ></textarea>
        <div class="actions">
          <button type="button" class="secondary-btn" data-testid="conflicts-agent-cancel" onclick={() => (commenting = false)}>Cancel</button>
          <button type="button" class="primary-btn" data-testid="conflicts-agent-send" disabled={working} onclick={mergeWithAgent}>Send to agent</button>
        </div>
      </div>
    {/if}

    <div class="dialog-footer">
      <div class="left">
        {#if list}
          {#if confirmAbort}
            <span class="hint">Put the vault back as it was before this sync?</span>
            <button type="button" class="danger-btn" data-testid="conflicts-abort-confirm" onclick={abort} disabled={working}>Abort sync</button>
            <button type="button" class="secondary-btn" onclick={() => (confirmAbort = false)}>Keep</button>
          {:else}
            <button type="button" class="secondary-btn" data-testid="conflicts-abort" onclick={abort} disabled={working}>Abort sync…</button>
          {/if}
        {/if}
      </div>
      <div class="actions">
        {#if list && !list.interrupted && open.length > 0 && agentReady && !commenting}
          <button type="button" class="secondary-btn merge-agent" data-testid="conflicts-merge-agent" disabled={working} onclick={() => (commenting = true)}>
            <Bot size={15} /> Merge with agent…
          </button>
        {/if}
        {#if list && !list.interrupted && open.length === 0}
          <button type="button" class="primary-btn" data-testid="conflicts-finish" onclick={finish} disabled={working}>Finish sync</button>
        {/if}
        <button type="button" class="secondary-btn" data-testid="conflicts-close" onclick={closeConflicts}>Close</button>
      </div>
    </div>
  </div>
</div>

<style>
  .dialog-modal {
    max-width: 860px;
  }
  .header {
    color: var(--muted-foreground);
  }
  .title {
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .conflicts {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .conflict {
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    padding: 0.6rem 0.75rem;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    flex-wrap: wrap;
  }
  .what {
    flex: 1;
    min-width: 10rem;
    display: flex;
    flex-direction: column;
    gap: 0.1rem;
  }
  .name {
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .kind {
    font-size: 0.8rem;
    color: var(--muted-foreground);
  }
  .asked {
    font-style: italic;
  }
  .buttons {
    display: flex;
    gap: 0.4rem;
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  .agent-comment {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.6rem 0.9rem;
    border-top: 1px solid var(--border);
  }
  .agent-comment .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.4rem;
  }
  .merge-agent {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
  }
  .dialog-footer {
    flex-wrap: wrap;
  }
  .left {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  .actions {
    flex-wrap: wrap;
  }
  .danger-btn {
    padding: 0.35rem 0.75rem;
    border: 1px solid #ef4444;
    border-radius: var(--radius, 8px);
    background: var(--bg);
    color: #ef4444;
    cursor: pointer;
    font: inherit;
    font-size: 0.85rem;
  }
  .danger-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
