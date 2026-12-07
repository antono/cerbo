<script lang="ts">
  /**
   * Vault info: where the open vault is, how much disk it takes, how many
   * objects of each type it holds and, for a git-backed vault, its branch,
   * remotes, commit count, first and last commit, with the uncommitted
   * changes and push/pull counts the git indicator knows.
   */
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { revealItemInDir } from '@tauri-apps/plugin-opener';
  import { Copy, Database, FolderOpen } from 'lucide-svelte';
  import { app } from './stores.svelte';
  import { gitState } from './git.svelte';
  import { changeCount, changesText, errorText } from './git-status';
  import { formatBytes, plural, shortDate, typeRows, type VaultStats } from './vault-info';

  let { onClose }: { onClose: () => void } = $props();

  const vault = $derived(app.vaults.find((v) => v.id === app.activeVaultId) ?? null);
  const status = $derived(gitState.vaultId === app.activeVaultId ? gitState.status : null);

  let stats = $state<VaultStats | null>(null);
  let error = $state('');

  function reveal(path: string) {
    revealItemInDir(path).catch((e) => (error = `Could not open the folder: ${errorText(e)}`));
  }

  function copy(text: string) {
    navigator.clipboard.writeText(text).catch((e) => (error = `Copy failed: ${errorText(e)}`));
  }

  onMount(() => {
    if (app.activeVaultId) {
      invoke<VaultStats>('vault_info', { vaultId: app.activeVaultId })
        .then((answer) => (stats = answer))
        .catch((e) => (error = errorText(e)));
    } else {
      error = 'No vault is open.';
    }
    function handleWindowKeydown(e: KeyboardEvent) {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onClose();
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
                <dt>{remote.name}</dt><dd class="mono">{remote.url}</dd>
              {:else}
                <dt>Remote</dt><dd>none</dd>
              {/each}
              {#if git.submodule}<dt>Repository</dt><dd class="mono">submodule, {git.gitDir}</dd>{/if}
            </dl>
          {:else}
            <p class="hint">This vault is not in git.</p>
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
    padding: 10vh 16px 0;
    z-index: 1000;
  }
  .dialog-modal {
    width: 100%;
    max-width: 560px;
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
    padding: 0.75rem 1rem;
    border-top: 1px solid var(--border);
  }
  .shortcuts {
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
  .primary-btn:hover {
    background: var(--primary-hover);
  }
</style>
