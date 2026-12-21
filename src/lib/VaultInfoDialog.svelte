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
   *
   * Rename next to the vault's name changes the name, the README heading and
   * the folder, which becomes `<new slug>.cerbo` (spec `vault-folder-name`,
   * "Rename a vault with its folder").
   */
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { revealItemInDir } from '@tauri-apps/plugin-opener';
  import { Copy, FolderOpen, Pencil } from 'lucide-svelte';
  import { app, askRemoveVaults, renameVault } from './stores.svelte';
  import { vaultFolderName, vaultSlug } from './vault-storage';
  import { ensureGitIdentity } from './git-identity.svelte';
  import { gitState, refreshGitStatus } from './git.svelte';
  import { runSync } from './git-sync.svelte';
  import { authState, sshState } from './git-auth.svelte';
  import RemoteUrlField from './RemoteUrlField.svelte';
  import { SSH_SUPPORTED } from './remote-url';
  import { changeCount, changesText, errorText } from './git-status';
  import {
    canConfirmSetup,
    formatBytes,
    gitSetupAction,
    originRemote,
    plural,
    remoteInput,
    setupConfirmText,
    shareText,
    shortDate,
    sizeSegments,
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

  /** The name typed in Rename, or `null` while it is closed. */
  let renaming = $state<string | null>(null);
  let renameError = $state('');
  let renameBusy = $state(false);
  let renameInput = $state<HTMLInputElement | null>(null);
  const renameFolder = $derived(renaming === null ? null : vaultFolderName(renaming));

  function startRename() {
    renaming = vault?.name ?? '';
    renameError = '';
    void tick().then(() => {
      renameInput?.focus();
      renameInput?.select();
    });
  }

  async function saveRename() {
    if (!vault || renaming === null || renameBusy) return;
    const id = vault.id;
    if (!vaultSlug(renaming)) {
      renameError = 'The name needs a letter or a digit.';
      return;
    }
    renameBusy = true;
    renameError = '';
    try {
      await renameVault(id, renaming.trim());
      renaming = null;
    } catch (e) {
      renameError = errorText(e);
    } finally {
      renameBusy = false;
    }
    await loadStats(id);
  }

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
      if (authState.question || sshState.passphrase || sshState.host || app.showGitIdentity) return;
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        // Esc in the URL field or the name field cancels the edit, not the dialog.
        if (editing) cancelSetup();
        else if (renaming !== null) {
          if (!renameBusy) renaming = null;
        } else onClose();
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
      <div class="heading">
        {#if renaming === null}
          <div class="name-row">
            <h3 class="vault-name" data-testid="vault-info-name">{vault?.name ?? 'Vault'}</h3>
            {#if vault}
              <button type="button" class="icon-btn" title="Rename vault" aria-label="Rename vault" onclick={startRename} data-testid="vault-info-rename"><Pencil size={14} /></button>
            {/if}
          </div>
        {:else}
          <form class="rename-form" onsubmit={(e) => { e.preventDefault(); void saveRename(); }}>
            <input
              type="text"
              bind:value={renaming}
              bind:this={renameInput}
              disabled={renameBusy}
              aria-label="Vault name"
              autocomplete="off"
              data-testid="vault-info-rename-input"
            />
            <div class="rename-actions">
              <button type="button" class="secondary-btn" onclick={() => (renaming = null)} disabled={renameBusy}>Cancel</button>
              <button type="submit" class="primary-btn" disabled={renameBusy} data-testid="vault-info-rename-save">{renameBusy ? 'Renaming…' : 'Rename'}</button>
            </div>
            {#if renameFolder}
              <p class="sub" data-testid="vault-info-rename-folder">Its folder becomes <code>{renameFolder}</code> (a vault inside a code project keeps its folder).</p>
            {/if}
            {#if renameError}
              <p class="rename-error" role="alert" data-testid="vault-info-rename-error">{renameError}</p>
            {/if}
          </form>
        {/if}
        {#if stats}
          <div class="path-row">
            <code class="path" data-testid="vault-info-path" title={vault ? `ID ${vault.id}` : undefined}>{stats.path}</code>
            <button type="button" class="icon-btn" title="Copy path" aria-label="Copy path" onclick={() => copy(stats!.path)}><Copy size={14} /></button>
            <button type="button" class="icon-btn" title="Show in file manager" aria-label="Show in file manager" onclick={() => reveal(stats!.path)}><FolderOpen size={14} /></button>
          </div>
        {/if}
      </div>
    </div>

    <div class="body">
      {#if stats}
        {@const segments = sizeSegments(stats.disk, stats.git)}
        {@const whole = segments.reduce((sum, seg) => sum + seg.bytes, 0)}
        <section>
          <div class="section-head">
            <h4>Size on disk</h4>
            <span class="total" data-testid="vault-info-size">{formatBytes(whole)} · {plural(stats.disk.files, 'file')}</span>
          </div>
          <div class="size-bar" role="img" aria-label="Size on disk: {segments.map((seg) => `${seg.label} ${formatBytes(seg.bytes)}`).join(', ')}" data-testid="vault-info-size-bar">
            {#each segments as seg (seg.id)}
              <span class="seg seg-{seg.id}" style:flex-grow={seg.share} title="{seg.label}: {formatBytes(seg.bytes)} ({shareText(seg.share)})"></span>
            {/each}
          </div>
          <ul class="legend" data-testid="vault-info-size-legend">
            {#each segments as seg (seg.id)}
              <li data-part={seg.id}>
                <span class="swatch seg-{seg.id}" aria-hidden="true"></span>
                <span class="legend-label">{seg.label}</span>
                <span class="legend-size">{formatBytes(seg.bytes)}</span>
                <span class="legend-share">{shareText(seg.share)}</span>
              </li>
            {/each}
          </ul>
          {#if stats.git?.submodule}<p class="sub">Git history lives outside the vault, in the code project's repository.</p>{/if}
        </section>

        <section>
          <div class="section-head">
            <h4>Objects</h4>
            <span class="total">{stats.objects.total}</span>
          </div>
          <ul class="chips" data-testid="vault-info-objects">
            {#each typeRows(stats.objects.byType) as [label, count] (label)}
              <li class="chip"><span class="chip-count">{count}</span> {label}</li>
            {/each}
            {#if stats.objects.trashed > 0}<li class="chip muted"><span class="chip-count">{stats.objects.trashed}</span> in trash</li>{/if}
            {#if stats.objects.notDownloaded > 0}<li class="chip muted"><span class="chip-count">{stats.objects.notDownloaded}</span> not downloaded</li>{/if}
          </ul>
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
                <RemoteUrlField
                  id="vault-info-remote-url"
                  bind:value={urlText}
                  bind:input={urlInput}
                  onkeydown={onUrlKeydown}
                  disabled={busy}
                  invalid={setupError !== ''}
                  testid="vault-info-remote-url"
                />
                <button type="button" class="primary-btn" data-testid="vault-info-setup-confirm" onclick={confirmSetup} disabled={busy || !canConfirmSetup(action, urlText)}>
                  {busy ? 'Working…' : setupConfirmText(action)}
                </button>
                <button type="button" class="secondary-btn" data-testid="vault-info-setup-cancel" onclick={cancelSetup} disabled={busy}>Cancel</button>
              </div>
              {#if action === 'enable'}
                <p class="sub">Makes a git repository in the vault folder and commits the vault. With a URL, the vault syncs with it right away.</p>
              {:else}
                <p class="sub">
                  {#if SSH_SUPPORTED}
                    An https URL without a user name or token (Cerbo asks for credentials when the remote needs them), or an SSH URL that signs in with your SSH key. The vault syncs right away.
                  {:else}
                    Only https URLs, without a user name or token: Cerbo asks for credentials when the remote needs them. The vault syncs right away.
                  {/if}
                </p>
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
    padding: 1rem 1.5rem 0.75rem;
    border-bottom: 1px solid var(--border);
  }
  .heading {
    min-width: 0;
  }
  .name-row {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    min-width: 0;
  }
  .rename-form {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    margin-bottom: 0.4rem;
  }
  .rename-form input {
    font: inherit;
    font-size: 1rem;
    padding: 0.35rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    background: var(--bg);
    color: var(--fg);
  }
  .rename-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
  .rename-error {
    margin: 0;
    color: #dc2626;
    font-size: 0.85rem;
    overflow-wrap: anywhere;
  }
  .vault-name {
    margin: 0 0 0.2rem;
    font-size: 1.15rem;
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
    gap: 1.25rem;
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
  }
  h4 {
    margin: 0;
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--fg);
  }
  .section-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 0.5rem;
    margin-bottom: 0.5rem;
  }
  .section-head .total {
    font-size: 0.8rem;
    color: var(--muted-foreground);
    font-variant-numeric: tabular-nums;
  }
  section > h4 {
    margin-bottom: 0.5rem;
  }
  .size-bar {
    display: flex;
    gap: 2px;
    height: 12px;
    border-radius: 6px;
    overflow: hidden;
    background: var(--border);
  }
  .seg {
    flex: 0 1 0;
    min-width: 3px;
  }
  .legend {
    list-style: none;
    margin: 0.6rem 0 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(11.5rem, 1fr));
    gap: 0.3rem 1rem;
    font-size: 0.8rem;
  }
  .legend li {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }
  .swatch {
    flex-shrink: 0;
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }
  .legend-label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .legend-size {
    font-variant-numeric: tabular-nums;
  }
  .legend-share {
    width: 2.5rem;
    text-align: right;
    color: var(--muted-foreground);
    font-variant-numeric: tabular-nums;
  }
  /* One hue per part; the same in both themes, readable on either. */
  .seg-pages { background: #3b82f6; }
  .seg-metadata { background: #8b5cf6; }
  .seg-structured { background: #14b8a6; }
  .seg-attachments { background: #f59e0b; }
  .seg-trash { background: #ef4444; }
  .seg-git { background: #64748b; }
  .seg-lfs { background: #94a3b8; }
  .seg-other { background: #d4d4d8; }
  .chips {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
  }
  .chip {
    padding: 0.15rem 0.55rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    font-size: 0.8rem;
    color: var(--muted-foreground);
  }
  .chip-count {
    color: var(--fg);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .chip.muted {
    border-style: dashed;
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
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .setup-row > :global(.remote-url-field) {
    flex: 1 1 18rem;
  }
</style>
