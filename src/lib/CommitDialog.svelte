<script lang="ts">
  /**
   * The Commit dialog (change `add-vault-git`, task 9.2; spec `vault-git`
   * "Agent drafts the commit message"). The subject and trailers Cerbo builds
   * show at once; the body is drafted by the vault's agent (the one chosen in
   * the Agent tab) and stays editable. Without an agent, or when the draft
   * takes more than 30 seconds, the person commits with their own body or
   * none: a commit never waits on the agent.
   *
   * Change `slim-window-toolbar` (design D3): this is the Commit & sync
   * dialog the git indicator opens. With a remote it also syncs: after the
   * commit ("Commit & sync"), or alone when there is nothing to commit.
   */
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { GitBranch } from 'lucide-svelte';
  import { app, closeAllDialogs, runEditorLeaveHooks } from './stores.svelte';
  import { agentStore } from './agent/store.svelte';
  import { gitState, refreshGitStatus } from './git.svelte';
  import { runSync, syncState } from './git-sync.svelte';
  import { ensureGitIdentity } from './git-identity.svelte';
  import { errorText, gitDialogMode, gitStatusLine } from './git-status';
  import {
    changedNote,
    commitChanges,
    draftNote,
    isConflict,
    loadDraftRequest,
    requestBody,
    type DraftRequest,
    type DraftState,
  } from './git-commit';

  let { onClose }: { onClose: () => void } = $props();

  const vaultId = app.activeVaultId;

  let request = $state<DraftRequest | null>(null);
  let loading = $state(true);
  let body = $state('');
  /** The person typed in the body field: a late draft does not replace it. */
  let edited = $state(false);
  let draft = $state<DraftState>({ status: 'drafting' });
  /** A draft that came after the person started typing. */
  let lateDraft = $state<string | null>(null);
  let committing = $state(false);
  let error = $state('');
  /** Said after a commit was refused because the vault changed meanwhile. */
  let changed = $state('');
  let closed = false;

  const note = $derived(request ? draftNote(draft) : null);
  const status = $derived(gitState.vaultId === vaultId ? gitState.status : null);
  const mode = $derived(loading ? 'none' : gitDialogMode(status, request !== null));
  const statusLine = $derived(status ? gitStatusLine(status, Date.now()) : '');
  const title = $derived(mode === 'commit-sync' ? 'Commit & sync' : mode === 'sync' ? 'Sync' : 'Commit');
  const commitLabel = $derived(body.trim() ? 'Commit' : 'Commit without description');
  const syncing = $derived(syncState.running !== null);

  async function load() {
    if (!vaultId) {
      loading = false;
      return;
    }
    try {
      // Pending edits of the open page are part of the commit.
      await runEditorLeaveHooks();
      request = await loadDraftRequest(invoke, vaultId);
    } catch (e) {
      error = errorText(e);
    } finally {
      loading = false;
    }
    if (!request) return;
    const connected = agentStore.connection.state === 'connected';
    if (connected && agentStore.agents === null) await agentStore.refreshAgents();
    const agent = connected ? agentStore.agent : null;
    const answer = await requestBody(invoke, vaultId, agent, request.prompt);
    if (closed) return;
    draft = answer.state;
    if (answer.state.status !== 'drafted') return;
    if (!edited || !body.trim()) {
      body = answer.body;
      edited = false;
    } else {
      lateDraft = answer.body;
    }
  }

  function useLateDraft() {
    if (lateDraft === null) return;
    body = lateDraft;
    lateDraft = null;
    edited = false;
  }

  /** Commit; with `thenSync`, sync once the commit is made. */
  async function commit(thenSync = false) {
    if (!vaultId || !request || committing) return;
    committing = true;
    error = '';
    changed = '';
    try {
      if (!(await ensureGitIdentity('commit'))) return;
      await runEditorLeaveHooks();
      await commitChanges(invoke, vaultId, body, request.fingerprint);
      await refreshGitStatus(vaultId);
      close();
      // What the sync did shows in the sync notice.
      if (thenSync) void runSync(vaultId);
    } catch (e) {
      if (isConflict(e)) {
        // Changes came in while the dialog was open: show them instead of
        // committing them under a message built for the earlier ones.
        await reloadRequest();
      } else {
        error = errorText(e);
      }
    } finally {
      committing = false;
    }
  }

  async function reloadRequest() {
    if (!vaultId || !request) return;
    const before = request;
    try {
      request = await loadDraftRequest(invoke, vaultId);
      changed = changedNote(before, request);
    } catch (e) {
      error = errorText(e);
    }
    void refreshGitStatus(vaultId);
  }

  function sync() {
    if (!vaultId || syncing) return;
    close();
    void runSync(vaultId);
  }

  /** The main action: what Ctrl+Enter does. */
  function primary() {
    if (mode === 'commit-sync') void commit(true);
    else if (mode === 'commit') void commit();
    else if (mode === 'sync') sync();
  }

  function openVaultInfo() {
    closed = true;
    closeAllDialogs();
    app.showVaultInfo = true;
  }

  function close() {
    closed = true;
    onClose();
  }

  onMount(() => {
    void load();
    function handleWindowKeydown(e: KeyboardEvent) {
      // The identity dialog asked from here answers its own keys.
      if (app.showGitIdentity) return;
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        close();
      } else if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
        e.preventDefault();
        e.stopPropagation();
        primary();
      }
    }
    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => {
      closed = true;
      window.removeEventListener('keydown', handleWindowKeydown, true);
    };
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop" onclick={close} role="presentation">
  <div
    class="dialog-modal commit-dialog"
    data-testid="commit-dialog"
    data-draft={draft.status}
    data-mode={mode}
    onclick={(e) => e.stopPropagation()}
    role="dialog"
    aria-modal="true"
    aria-label={title}
    tabindex="-1"
  >
    <div class="header">
      <GitBranch size={18} class="icon" />
      <span class="title">{title}</span>
      {#if statusLine}<span class="status-line" data-testid="commit-status">{statusLine}</span>{/if}
    </div>

    <div class="body">
      {#if loading}
        <div class="hint">Loading…</div>
      {:else if !request}
        {#if !error}
          <div class="hint" data-testid="commit-nothing">
            Nothing to commit.
            {#if mode === 'sync'}
              Sync pulls new commits from the remote and pushes yours.
            {:else}
              To sync with another device, <button type="button" class="link-btn" data-testid="commit-vault-info" onclick={openVaultInfo}>add a remote in Vault info</button>.
            {/if}
          </div>
        {/if}
      {:else}
        {#if mode === 'commit-sync'}
          <div class="why" data-testid="commit-sync-why">
            Sync moves commits, not loose edits: these changes are committed first, then Cerbo pulls new commits from the remote and pushes yours.
          </div>
        {/if}
        <div class="field">
          <span class="field-label">Subject</span>
          <div class="subject" data-testid="commit-subject">{request.subject}</div>
        </div>

        <div class="field">
          <label class="field-label" for="commit-body">Description</label>
          <textarea
            id="commit-body"
            data-testid="commit-body"
            rows="5"
            placeholder={draft.status === 'drafting' ? 'Waiting for the agent’s draft… or write your own' : 'What changed and why (optional)'}
            bind:value={body}
            oninput={() => (edited = true)}
            disabled={committing}
            spellcheck="true"
          ></textarea>
          {#if note}
            <div class="hint" class:busy={draft.status === 'drafting'} data-testid="commit-draft-note">{note}</div>
          {/if}
          {#if lateDraft !== null}
            <div class="late">
              <span class="hint">The agent’s draft came after you started writing.</span>
              <button type="button" class="secondary-btn" data-testid="commit-use-draft" onclick={useLateDraft}>Use the draft</button>
            </div>
          {/if}
        </div>

        <div class="field">
          <span class="field-label">Trailers</span>
          <pre class="trailers" data-testid="commit-trailers">{request.trailers.join('\n')}</pre>
        </div>
      {/if}

      {#if changed}
        <div class="error-msg" role="alert" data-testid="commit-changed">{changed}</div>
      {/if}
      {#if error}
        <div class="error-msg" role="alert" data-testid="commit-error">{error}</div>
      {/if}
    </div>

    <div class="dialog-footer">
      <div class="shortcuts">{#if mode !== 'none'}<span><kbd>ctrl</kbd>+<kbd>enter</kbd> {title.toLowerCase()}</span>{/if} <span><kbd>esc</kbd> to close</span></div>
      <div class="actions">
        <button type="button" class="secondary-btn" data-testid="commit-cancel" onclick={close}>Cancel</button>
        {#if mode === 'commit-sync'}
          <button type="button" class="secondary-btn" data-testid="commit-confirm" onclick={() => commit()} disabled={committing}>
            {committing ? 'Committing…' : 'Commit only'}
          </button>
          <button type="button" class="primary-btn" data-testid="commit-sync" onclick={() => commit(true)} disabled={committing || syncing}>
            {committing ? 'Committing…' : 'Commit & sync'}
          </button>
        {:else if mode === 'commit'}
          <button type="button" class="primary-btn" data-testid="commit-confirm" onclick={() => commit()} disabled={committing}>
            {committing ? 'Committing…' : commitLabel}
          </button>
        {:else if mode === 'sync'}
          <button type="button" class="primary-btn" data-testid="commit-sync" onclick={sync} disabled={syncing}>
            {syncing ? 'Syncing…' : 'Sync'}
          </button>
        {/if}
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
    padding: 12vh 16px 0;
    z-index: 1000;
  }
  .dialog-modal {
    width: 100%;
    max-width: 640px;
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
  }
  .header .title {
    font-size: 0.95rem;
    font-weight: 600;
    color: var(--fg);
  }
  .status-line {
    margin-left: auto;
    font-size: 0.8rem;
    color: var(--muted-foreground);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .why {
    font-size: 0.85rem;
    padding: 0.5rem 0.75rem;
    border-left: 3px solid var(--primary);
    background: var(--sidebar-bg);
    border-radius: 0 var(--radius, 8px) var(--radius, 8px) 0;
  }
  .link-btn {
    padding: 0;
    border: none;
    background: none;
    color: var(--primary);
    cursor: pointer;
    font: inherit;
  }
  .link-btn:hover {
    text-decoration: underline;
  }
  .body {
    padding: 1.25rem 1.5rem;
    display: flex;
    flex-direction: column;
    gap: 1rem;
    overflow-y: auto;
    min-height: 0;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .field-label {
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--muted-foreground);
    text-transform: uppercase;
  }
  .subject {
    font-weight: 600;
    overflow-wrap: anywhere;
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
    font: inherit;
    font-size: 0.9rem;
    line-height: 1.45;
  }
  .trailers {
    margin: 0;
    padding: 0.5rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    background: var(--sidebar-bg);
    color: var(--muted-foreground);
    font-size: 0.75rem;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-height: 10rem;
    overflow-y: auto;
  }
  .hint {
    font-size: 0.85rem;
    color: var(--muted-foreground);
    margin: 0;
  }
  .hint.busy {
    font-style: italic;
  }
  .late {
    display: flex;
    align-items: center;
    gap: 0.75rem;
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
  }
  .shortcuts {
    font-size: 0.75rem;
    color: var(--muted-foreground);
  }
  .actions {
    display: flex;
    gap: 0.5rem;
  }
  .secondary-btn {
    padding: 0.4rem 0.8rem;
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    background: var(--bg);
    color: var(--fg);
    cursor: pointer;
    font: inherit;
    font-size: 0.85rem;
  }
  .primary-btn {
    padding: 0.4rem 1rem;
    border: none;
    border-radius: var(--radius, 8px);
    background: var(--primary);
    color: var(--primary-foreground);
    cursor: pointer;
    font: inherit;
    font-size: 0.85rem;
  }
  .primary-btn:disabled,
  .secondary-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
