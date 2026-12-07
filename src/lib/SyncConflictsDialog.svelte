<script lang="ts">
  /**
   * The conflict list of a sync that stopped on conflicts (change
   * `add-vault-git`, task 9.4; spec `vault-git` "Conflicts stop sync"): each
   * conflicted object by title and conflict kind, resolved by taking one side,
   * editing the page text, or asking the vault's agent; or the whole sync
   * aborted, which puts the vault back as it was before it. Once the last
   * conflict is resolved the sync goes on by itself: the merge commit is made
   * and pushed. The list is read again every few seconds, so a conflict an
   * agent resolved leaves it.
   */
  import { onMount } from 'svelte';
  import { GitMerge } from 'lucide-svelte';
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
  import {
    agentResolvePrompt,
    canEdit,
    conflictKindLabel,
    editStart,
    hasConflictMarkers,
    resolutionLabels,
    type Conflict,
  } from './git-sync';

  /** How often the list is read again while it is open. */
  const REFRESH_MS = 3_000;

  const vaultId = $derived(syncState.conflictsVault);
  const list = $derived(syncState.conflicts);
  const open = $derived(list?.conflicts ?? []);
  const working = $derived(syncState.busy || syncState.running !== null);

  /** The conflict whose text is being edited, and the text. */
  let editing = $state<string | null>(null);
  let editText = $state('');
  let editWarning = $state('');
  /** Conflicts handed to the agent, by object. */
  let asked = $state<Record<string, boolean>>({});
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

  function startEdit(c: Conflict) {
    editing = key(c);
    editText = editStart(c);
    editWarning = '';
  }

  async function saveEdit(c: Conflict) {
    if (!vaultId) return;
    if (hasConflictMarkers(editText)) {
      editWarning = 'The text still holds conflict markers (<<<<<<< and >>>>>>> lines with the ======= between them). Remove them first.';
      return;
    }
    if (await resolveConflict(vaultId, c.object, { content: editText }, c.kind)) {
      editing = null;
      editText = '';
    }
  }

  async function askAgent(c: Conflict) {
    showPanelNow('right');
    selectRightPanelTab('agent');
    const uuid = /^[0-9a-f-]{36}$/i.test(c.object);
    const sent = await agentStore.send(agentResolvePrompt(c), uuid ? [{ path: c.object, title: c.title }] : []);
    if (sent) asked = { ...asked, [c.object]: true };
    else syncState.error = agentStore.error ?? 'The agent could not be asked.';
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
      if (vaultId && !working && editing === null) void loadConflicts(vaultId);
    }, REFRESH_MS);
    function onKey(e: KeyboardEvent) {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        if (editing !== null) editing = null;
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
        <ul class="conflicts">
          {#each open as c (key(c))}
            {@const labels = resolutionLabels(c)}
            <li class="conflict" data-testid="conflict" data-object={c.object} data-kind={c.kind}>
              <div class="row">
                <div class="what">
                  <span class="name" data-testid="conflict-title">{c.title}</span>
                  <span class="kind" data-testid="conflict-kind">{conflictKindLabel(c)}{#if c.properties?.length}: {c.properties.join(', ')}{/if}</span>
                  {#if asked[c.object]}<span class="asked" data-testid="conflict-asked">Asked the agent</span>{/if}
                </div>
                <div class="buttons">
                  <button type="button" class="secondary-btn" data-testid="conflict-ours" disabled={working} onclick={() => take(c, 'ours')}>{labels.ours}</button>
                  <button type="button" class="secondary-btn" data-testid="conflict-theirs" disabled={working} onclick={() => take(c, 'theirs')}>{labels.theirs}</button>
                  {#if canEdit(c)}
                    <button type="button" class="secondary-btn" data-testid="conflict-edit" disabled={working} onclick={() => startEdit(c)}>Edit</button>
                  {/if}
                  {#if agentReady}
                    <button type="button" class="secondary-btn" data-testid="conflict-ask-agent" disabled={working} onclick={() => askAgent(c)}>Ask agent</button>
                  {/if}
                </div>
              </div>
              {#if editing === key(c)}
                <div class="edit">
                  <details>
                    <summary>This machine’s text</summary>
                    <pre data-testid="conflict-local">{c.local ?? ''}</pre>
                  </details>
                  <details>
                    <summary>The remote’s text</summary>
                    <pre data-testid="conflict-remote">{c.remote ?? ''}</pre>
                  </details>
                  <textarea data-testid="conflict-edit-text" rows="10" bind:value={editText} disabled={working} spellcheck="true"></textarea>
                  {#if editWarning}<div class="error-msg" data-testid="conflict-edit-warning">{editWarning}</div>{/if}
                  <div class="buttons">
                    <button type="button" class="secondary-btn" onclick={() => (editing = null)} disabled={working}>Cancel</button>
                    <button type="button" class="primary-btn" data-testid="conflict-edit-save" onclick={() => saveEdit(c)} disabled={working}>Use this text</button>
                  </div>
                </div>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}

      {#if syncState.error}
        <div class="error-msg" role="alert" data-testid="conflicts-error">{syncState.error}</div>
      {/if}
    </div>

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
        {#if list && !list.interrupted && open.length === 0}
          <button type="button" class="primary-btn" data-testid="conflicts-finish" onclick={finish} disabled={working}>Finish sync</button>
        {/if}
        <button type="button" class="secondary-btn" data-testid="conflicts-close" onclick={closeConflicts}>Close</button>
      </div>
    </div>
  </div>
</div>

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.4);
    backdrop-filter: blur(2px);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: 10vh 16px 0;
    z-index: 1000;
  }
  .dialog-modal {
    width: 100%;
    max-width: 720px;
    max-height: 80vh;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg, 12px);
    box-shadow: 0 10px 40px rgba(0, 0, 0, 0.2);
    display: flex;
    flex-direction: column;
  }
  .header {
    display: flex;
    align-items: center;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--border);
    gap: 0.75rem;
    background: var(--sidebar-bg);
    border-radius: var(--radius-lg, 12px) var(--radius-lg, 12px) 0 0;
    color: var(--muted-foreground);
  }
  .header .title {
    font-size: 0.9rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .body {
    padding: 1rem 1.25rem;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    overflow-y: auto;
    min-height: 0;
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
  .kind,
  .asked {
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
  .edit {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  details summary {
    cursor: pointer;
    font-size: 0.8rem;
    color: var(--muted-foreground);
  }
  pre {
    margin: 0.3rem 0 0;
    padding: 0.5rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    background: var(--sidebar-bg);
    font-size: 0.8rem;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-height: 10rem;
    overflow-y: auto;
  }
  textarea {
    width: 100%;
    box-sizing: border-box;
    resize: vertical;
    padding: 0.5rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    background: var(--bg);
    color: var(--fg);
    font-family: var(--font-mono, monospace);
    font-size: 0.85rem;
    line-height: 1.45;
  }
  .hint {
    font-size: 0.85rem;
    color: var(--muted-foreground);
    margin: 0;
  }
  .error-msg {
    font-size: 0.85rem;
    color: #ef4444;
    overflow-wrap: anywhere;
  }
  .dialog-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    padding: 0.75rem 1rem;
    border-top: 1px solid var(--border);
    flex-wrap: wrap;
  }
  .left,
  .actions {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  .secondary-btn,
  .danger-btn {
    padding: 0.35rem 0.75rem;
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    background: var(--bg);
    color: var(--fg);
    cursor: pointer;
    font: inherit;
    font-size: 0.85rem;
  }
  .danger-btn {
    border-color: #ef4444;
    color: #ef4444;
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
  .primary-btn:disabled,
  .secondary-btn:disabled,
  .danger-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
