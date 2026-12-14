<script lang="ts">
  /**
   * Vault info: where the open vault is, how much disk it takes, how many
   * objects of each type it holds and, for a git-backed vault, its branch,
   * remotes, commit count, first and last commit, with the uncommitted
   * changes and push/pull counts the git indicator knows.
   *
   * The Git section also sets git up (change `add-git-setup-in-vault-info`;
   * spec `vault-git`, "Git setup in Vault info"): Enable git (with an
   * optional remote URL) for a vault without a repository, Add remote for
   * one without `origin`, Change next to `origin`. After a remote is set the
   * vault syncs at once (`runSync`, with its sign-in prompt and notices), and
   * the dialog and the git indicator read the new state.
   */
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { revealItemInDir } from '@tauri-apps/plugin-opener';
  import { Copy, Database, FolderOpen } from 'lucide-svelte';
  import { app, askRemoveVaults } from './stores.svelte';
  import { ensureGitIdentity } from './git-identity.svelte';
  import { gitState, refreshGitStatus } from './git.svelte';
  import { runSync } from './git-sync.svelte';
  import { authState } from './git-auth.svelte';
  import { changeCount, changesText, errorText } from './git-status';
  import {
    canConfirmSetup,
    formatBytes,
    gitSetupAction,
    originRemote,
    plural,
    remoteInput,
    setupConfirmText,
    shortDate,
    syncAfterSetup,
    typeRows,
    type GitInitAnswer,
    type GitRemoteAnswer,
    type GitSetupAction,
    type VaultStats,
  } from './vault-info';

  let { onClose }: { onClose: () => void } = $props();

  const vault = $derived(app.vaults.find((v) => v.id === app.activeVaultId) ?? null);
  const status = $derived(gitState.vaultId === app.activeVaultId ? gitState.status : null);

  let stats = $state<VaultStats | null>(null);
  let error = $state('');

  /** The setup step whose URL field is open, if one is. */
  let editing = $state<GitSetupAction | null>(null);
  let urlText = $state('');
  /** Why the last setup step was refused, shown next to the field. */
  let setupError = $state('');
  let busy = $state(false);
  let urlInput = $state<HTMLInputElement | null>(null);

  function loadStats(vaultId: string): Promise<void> {
    return invoke<VaultStats>('vault_info', { vaultId })
      .then((answer) => {
        stats = answer;
      })
      .catch((e) => {
        error = errorText(e);
      });
  }

  function startSetup(action: GitSetupAction) {
    editing = action;
    urlText = action === 'change' ? (originRemote(stats?.git ?? null)?.url ?? '') : '';
    setupError = '';
    void tick().then(() => {
      urlInput?.focus();
      urlInput?.select();
    });
  }

  function cancelSetup() {
    editing = null;
    urlText = '';
    setupError = '';
  }

  /** Run the open step; on success read the vault again and, once a remote is set, sync. */
  async function confirmSetup() {
    const action = editing;
    const vaultId = app.activeVaultId;
    if (!action || !vaultId || busy || !canConfirmSetup(action, urlText)) return;
    busy = true;
    setupError = '';
    try {
      if (action === 'enable' && !(await ensureGitIdentity('first commit'))) return;
      const url = remoteInput(urlText);
      const answer =
        action === 'enable'
          ? await invoke<GitInitAnswer>('git_init', { vaultId, remote: url })
          : await invoke<GitRemoteAnswer>('git_set_remote', { vaultId, url });
      editing = null;
      urlText = '';
      await Promise.all([loadStats(vaultId), refreshGitStatus(vaultId)]);
      // A failed Sync keeps the remote; its error shows in the sync notice.
      if (syncAfterSetup(action, answer)) void runSync(vaultId);
    } catch (e) {
      setupError = errorText(e);
    } finally {
      busy = false;
    }
  }

  function onUrlKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      void confirmSetup();
    }
  }

  function reveal(path: string) {
    revealItemInDir(path).catch((e) => (error = `Could not open the folder: ${errorText(e)}`));
  }

  function copy(text: string) {
    navigator.clipboard.writeText(text).catch((e) => (error = `Copy failed: ${errorText(e)}`));
  }

  onMount(() => {
    if (app.activeVaultId) {
      void loadStats(app.activeVaultId);
    } else {
      error = 'No vault is open.';
    }
    function handleWindowKeydown(e: KeyboardEvent) {
      // The sign-in dialog of a Sync started here answers its own Esc.
      if (authState.question || app.showGitIdentity) return;
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        // Esc in the URL field cancels the edit, not the dialog.
        if (editing) cancelSetup();
        else onClose();
      }
    }
    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => window.removeEventListener('keydown', handleWindowKeydown, true);
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop" onclick={onClose} role="presentation">
  <div class="dialog-modal" onclick={(e) => e.stopPropagation()} role="dialog" aria-modal="true" aria-label="Vault info" tabindex="-1" data-testid="vault-info-dialog">
    <div class="header">
      <Database size={18} />
      <span class="title">Vault info</span>
      {#if vault}<span class="vault-name">{vault.name}</span>{/if}
    </div>

    <div class="body">
      {#if stats}
        <section>
          <h4>Location</h4>
          <div class="path-row">
            <code class="path" data-testid="vault-info-path">{stats.path}</code>
            <button type="button" class="icon-btn" title="Copy path" aria-label="Copy path" onclick={() => copy(stats!.path)}><Copy size={14} /></button>
            <button type="button" class="icon-btn" title="Show in file manager" aria-label="Show in file manager" onclick={() => reveal(stats!.path)}><FolderOpen size={14} /></button>
          </div>
          {#if vault}<div class="sub">ID {vault.id}</div>{/if}
        </section>

        <section>
          <h4>Size on disk</h4>
          <dl class="rows">
            <dt>Total</dt><dd data-testid="vault-info-size">{formatBytes(stats.disk.total)} · {plural(stats.disk.files, 'file')}</dd>
            <dt>Objects</dt><dd>{formatBytes(stats.disk.objects)}</dd>
            {#if stats.disk.trash > 0}<dt>Trash</dt><dd>{formatBytes(stats.disk.trash)}</dd>{/if}
            {#if stats.git}<dt>Git history</dt><dd>{formatBytes(stats.disk.git)}{stats.git.submodule ? ' (outside the vault)' : ''}</dd>{/if}
          </dl>
        </section>

        <section>
          <h4>Objects</h4>
          <dl class="rows" data-testid="vault-info-objects">
            {#each typeRows(stats.objects.byType) as [label, count] (label)}
              <dt>{label}</dt><dd>{count}</dd>
            {/each}
            <dt class="strong">Total</dt><dd class="strong">{stats.objects.total}</dd>
            {#if stats.objects.trashed > 0}<dt>In trash</dt><dd>{stats.objects.trashed}</dd>{/if}
            {#if stats.objects.notDownloaded > 0}<dt>Not downloaded</dt><dd>{plural(stats.objects.notDownloaded, 'attachment')}</dd>{/if}
          </dl>
        </section>

        <section>
          <h4>Git</h4>
          {#if stats.git}
            {@const git = stats.git}
            <dl class="rows" data-testid="vault-info-git">
              <dt>Branch</dt><dd>{git.branch ?? 'detached HEAD'}</dd>
              <dt>Commits</dt><dd data-testid="vault-info-commits">{git.commitCount}</dd>
              {#if git.lastCommit}
                <dt>Last commit</dt>
                <dd><code>{git.lastCommit.commit.slice(0, 7)}</code> {git.lastCommit.subject}<span class="sub"> · {git.lastCommit.author}, {shortDate(git.lastCommit.date)}</span></dd>
              {/if}
              {#if git.firstCommit && git.commitCount > 1}
                <dt>First commit</dt><dd>{shortDate(git.firstCommit.date)}</dd>
              {/if}
              {#if status}
                <dt>Uncommitted</dt><dd>{changesText(changeCount(status))}</dd>
                {#if status.has_remote && (status.ahead !== null || status.behind !== null)}
                  <dt>Remote</dt><dd>{status.ahead ?? 0} to push, {status.behind ?? 0} to pull</dd>
                {/if}
              {/if}
              {#each git.remotes as remote (remote.name)}
                <dt>{remote.name}</dt>
                <dd class="remote-row">
                  <span class="mono" data-testid={remote.name === 'origin' ? 'vault-info-origin' : undefined}>{remote.url}</span>
                  {#if remote.name === 'origin' && editing !== 'change'}
                    <button type="button" class="link-btn" data-testid="vault-info-change-remote" onclick={() => startSetup('change')} disabled={busy}>Change</button>
                  {/if}
                </dd>
              {/each}
              {#if !originRemote(git)}
                <dt>Remote</dt>
                <dd class="remote-row">
                  <span data-testid="vault-info-no-remote">none</span>
                  {#if editing !== 'add'}
                    <button type="button" class="link-btn" data-testid="vault-info-add-remote" onclick={() => startSetup('add')} disabled={busy}>Add remote</button>
                  {/if}
                </dd>
              {/if}
              {#if git.submodule}<dt>Repository</dt><dd class="mono">submodule, {git.gitDir}</dd>{/if}
            </dl>
          {:else}
            <div class="remote-row">
              <p class="hint">This vault is not in git.</p>
              {#if editing !== 'enable'}
                <button type="button" class="link-btn" data-testid="vault-info-enable-git" onclick={() => startSetup('enable')} disabled={busy}>Enable git</button>
              {/if}
            </div>
          {/if}
          {#if editing && editing === gitSetupAction(stats.git)}
            {@const action = editing}
            <div class="setup" data-testid="vault-info-git-setup">
              <label class="setup-label" for="vault-info-remote-url">
                {action === 'enable' ? 'Remote URL (optional)' : 'Remote URL'}
              </label>
              <div class="setup-row">
                <input
                  id="vault-info-remote-url"
                  class="url-input"
                  type="url"
                  placeholder="https://forge.example/you/notes.git"
                  autocomplete="off"
                  spellcheck="false"
                  bind:value={urlText}
                  bind:this={urlInput}
                  onkeydown={onUrlKeydown}
                  disabled={busy}
                  aria-invalid={setupError !== ''}
                  data-testid="vault-info-remote-url"
                />
                <button type="button" class="primary-btn" data-testid="vault-info-setup-confirm" onclick={confirmSetup} disabled={busy || !canConfirmSetup(action, urlText)}>
                  {busy ? 'Working…' : setupConfirmText(action)}
                </button>
                <button type="button" class="secondary-btn" data-testid="vault-info-setup-cancel" onclick={cancelSetup} disabled={busy}>Cancel</button>
              </div>
              {#if action === 'enable'}
                <p class="sub">Makes a git repository in the vault folder and commits the vault. With a URL, the vault syncs with it right away.</p>
              {:else}
                <p class="sub">Only https URLs, without a user name or token: Cerbo asks for credentials when the remote needs them. The vault syncs right away.</p>
              {/if}
              {#if setupError}
                <div class="error-msg" role="alert" data-testid="vault-info-setup-error">{setupError}</div>
              {/if}
            </div>
          {/if}
        </section>
      {:else if !error}
        <p class="hint">Counting…</p>
      {/if}
      {#if error}
        <div class="error-msg" role="alert">{error}</div>
      {/if}
    </div>

    <div class="dialog-footer">
      <div class="shortcuts"><span><kbd>esc</kbd> to close</span></div>
      <!-- Unregisters only; the confirmation says the files stay. -->
      <button
        type="button"
        class="secondary-btn"
        data-testid="vault-info-remove"
        onclick={() => app.activeVaultId && askRemoveVaults([app.activeVaultId])}
      >Remove from list</button>
      <button type="button" class="primary-btn" onclick={onClose}>Close</button>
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
    /* The dialog fits the visible screen (phones too): a capped top gap, room below. */
    padding: min(15dvh, 6rem) 16px 16px;
    z-index: 1000;
  }
  .dialog-modal {
    width: 100%;
    max-width: 560px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg, 12px);
    box-shadow: 0 10px 40px rgba(0, 0, 0, 0.2);
    display: flex;
    flex-direction: column;
    max-height: 100%;
    min-height: 0;
  }
  .header {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--border);
    background: var(--sidebar-bg);
    border-radius: var(--radius-lg, 12px) var(--radius-lg, 12px) 0 0;
    color: var(--muted-foreground);
  }
  .title {
    font-size: 0.9rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .vault-name {
    margin-left: auto;
    font-weight: 600;
    color: var(--fg);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .body {
    padding: 1rem 1.5rem;
    display: flex;
    flex-direction: column;
    gap: 1.1rem;
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
  }
  h4 {
    margin: 0 0 0.4rem;
    font-size: 0.7rem;
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--muted-foreground);
  }
  .path-row {
    display: flex;
    align-items: center;
    gap: 0.25rem;
  }
  .path {
    flex: 1;
    min-width: 0;
    font-size: 0.8rem;
    overflow-wrap: anywhere;
    user-select: text;
  }
  .icon-btn {
    display: flex;
    padding: 0.3rem;
    border: none;
    border-radius: var(--radius);
    background: none;
    color: var(--muted-foreground);
    cursor: pointer;
  }
  .icon-btn:hover {
    background: var(--accent-hover);
    color: var(--fg);
  }
  .rows {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.3rem 1rem;
    margin: 0;
    font-size: 0.85rem;
  }
  dt {
    color: var(--muted-foreground);
  }
  dd {
    margin: 0;
    color: var(--fg);
    overflow-wrap: anywhere;
    user-select: text;
  }
  .strong {
    font-weight: 600;
  }
  .mono,
  code {
    font-family: ui-monospace, monospace;
    font-size: 0.8rem;
  }
  .sub {
    font-size: 0.75rem;
    color: var(--muted-foreground);
  }
  .hint {
    font-size: 0.85rem;
    color: var(--muted-foreground);
    margin: 0;
  }
  .error-msg {
    font-size: 0.85rem;
    color: #ef4444;
  }
  .dialog-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.75rem 1rem;
    border-top: 1px solid var(--border);
  }
  .shortcuts {
    margin-right: auto;
    font-size: 0.75rem;
    color: var(--muted-foreground);
  }
  .primary-btn {
    padding: 0.4rem 0.8rem;
    border: 1px solid var(--primary);
    border-radius: var(--radius, 8px);
    background: var(--primary);
    color: var(--primary-foreground);
    cursor: pointer;
    font: inherit;
    font-size: 0.85rem;
  }
  .primary-btn:hover:not(:disabled) {
    background: var(--primary-hover);
  }
  .primary-btn:disabled,
  .secondary-btn:disabled,
  .link-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .secondary-btn {
    padding: 0.4rem 0.8rem;
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    background: none;
    color: var(--fg);
    cursor: pointer;
    font: inherit;
    font-size: 0.85rem;
  }
  .secondary-btn:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .remote-row {
    display: flex;
    align-items: baseline;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  .link-btn {
    padding: 0;
    border: none;
    background: none;
    color: var(--primary);
    cursor: pointer;
    font: inherit;
    font-size: 0.8rem;
  }
  .link-btn:hover:not(:disabled) {
    text-decoration: underline;
  }
  .setup {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    margin-top: 0.6rem;
  }
  .setup-label {
    font-size: 0.8rem;
    color: var(--muted-foreground);
  }
  .setup-row {
    display: flex;
    gap: 0.4rem;
  }
  .url-input {
    flex: 1;
    min-width: 0;
    padding: 0.4rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    background: var(--bg);
    color: var(--fg);
    font-family: ui-monospace, monospace;
    font-size: 0.8rem;
  }
  .url-input[aria-invalid='true'] {
    border-color: #ef4444;
  }
</style>
