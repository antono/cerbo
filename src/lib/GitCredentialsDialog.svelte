<script lang="ts">
  /**
   * Git credentials settings (spec `vault-git-credentials`, "Forget
   * credentials"): the remote hosts of the registered vaults, whether a token
   * is stored for each, and Forget. A host typed by hand can be forgotten too.
   */
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { KeyRound } from 'lucide-svelte';
  import { forgetHost, hostLabel, loadOverview, logoutMessage, overviewNote, type CredentialsOverview } from './git-credentials';

  let { onClose }: { onClose: () => void } = $props();

  let overview = $state<CredentialsOverview | null>(null);
  let error = $state('');
  let message = $state('');
  let busy = $state(false);
  let typed = $state('');

  const note = $derived(overview ? overviewNote(overview) : null);

  async function refresh() {
    try {
      overview = await loadOverview(invoke);
    } catch (e) {
      error = String(e);
    }
  }

  async function forget(host: string) {
    if (busy || !host.trim()) return;
    busy = true;
    error = '';
    message = '';
    try {
      const base = overview ?? { available: true, error: null, hosts: [] };
      const result = await forgetHost(invoke, base, host.trim());
      overview = result.overview;
      message = logoutMessage(result.report);
      typed = '';
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    void refresh();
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
  <div class="dialog-modal git-credentials" onclick={(e) => e.stopPropagation()} role="dialog" aria-modal="true" aria-label="Git credentials" tabindex="-1">
    <div class="header">
      <KeyRound size={18} class="icon" />
      <span class="title">Git credentials</span>
    </div>

    <div class="body">
      <p class="hint">
        Tokens for git remotes live in the system credential store, one per host. Forget one to sign in again,
        for example with a new token; the next push or fetch asks for it.
      </p>

      {#if overview === null && !error}
        <div class="hint">Loading…</div>
      {:else if overview}
        {#if overview.hosts.length > 0}
          <ul class="hosts">
            {#each overview.hosts as host (host.host)}
              <li class="host-row" data-host={host.host}>
                <div class="host-text">
                  <span class="host-name">{hostLabel(host.host)}</span>
                  <span class="host-vaults">{host.vaults.join(', ')}</span>
                </div>
                <span class="host-state">{host.stored ? 'Token stored' : 'No token stored'}</span>
                <button type="button" class="secondary-btn forget" onclick={() => forget(host.host)} disabled={busy || !host.stored}>Forget</button>
              </li>
            {/each}
          </ul>
        {/if}
        {#if note}
          <div class="hint note">{note}</div>
        {/if}
      {/if}

      <form class="manual" onsubmit={(e) => { e.preventDefault(); void forget(typed); }}>
        <label for="git-credentials-host" class="field-label">Other host</label>
        <div class="manual-row">
          <input id="git-credentials-host" type="text" placeholder="forge.example" bind:value={typed} disabled={busy} autocomplete="off" spellcheck="false" />
          <button type="submit" class="secondary-btn" disabled={busy || !typed.trim()}>Forget</button>
        </div>
      </form>

      {#if message}
        <div class="message" role="status">{message}</div>
      {/if}
      {#if error}
        <div class="error-msg" role="alert">{error}</div>
      {/if}
    </div>

    <div class="dialog-footer">
      <div class="shortcuts"><span><kbd>esc</kbd> to close</span></div>
      <button type="button" class="primary-btn" onclick={onClose}>Done</button>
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
    padding: 20vh 16px 0;
    z-index: 1000;
  }
  .dialog-modal {
    width: 100%;
    max-width: 540px;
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
    font-size: 0.9rem;
    font-weight: 600;
    color: var(--muted-foreground);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .body {
    padding: 1.25rem 1.5rem;
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }
  .hint {
    font-size: 0.85rem;
    color: var(--muted-foreground);
    margin: 0;
  }
  .hosts {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
  }
  .host-row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.6rem 0.75rem;
  }
  .host-row + .host-row {
    border-top: 1px solid var(--border);
  }
  .host-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }
  .host-name {
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .host-vaults,
  .host-state {
    font-size: 0.8rem;
    color: var(--muted-foreground);
  }
  .field-label {
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--muted-foreground);
    text-transform: uppercase;
  }
  .manual {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .manual-row {
    display: flex;
    gap: 0.5rem;
  }
  .manual-row input {
    flex: 1;
    min-width: 0;
    padding: 0.45rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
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
  .secondary-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .message {
    font-size: 0.85rem;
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
    padding: 0.4rem 1rem;
    border: none;
    border-radius: var(--radius, 8px);
    background: var(--primary);
    color: var(--primary-foreground);
    cursor: pointer;
    font: inherit;
    font-size: 0.85rem;
  }
</style>
