<script lang="ts">
  /**
   * Git sign-in for a Sync or a submodule Fetch (spec
   * `vault-git-credentials`, "Asking for credentials"): the remote wants a
   * user name and a personal access token. cerboid uses them for the call
   * that asked and stores them in the system credential store only once it
   * worked. The token field is cleared whenever the dialog closes.
   */
  import { onMount } from 'svelte';
  import { KeyRound } from 'lucide-svelte';
  import { answerCredentials, authState, lastUsername } from './git-auth.svelte';

  let username = $state(lastUsername());
  let token = $state('');
  let usernameInput = $state<HTMLInputElement | null>(null);
  let tokenInput = $state<HTMLInputElement | null>(null);

  const canSubmit = $derived(username.trim() !== '' && token !== '');

  function submit() {
    if (!canSubmit) return;
    const answer = { username: username.trim(), token };
    token = '';
    answerCredentials(answer);
  }

  function cancel() {
    token = '';
    answerCredentials(null);
  }

  onMount(() => {
    if (username) tokenInput?.focus();
    else usernameInput?.focus();
    function handleWindowKeydown(e: KeyboardEvent) {
      e.stopPropagation();
      if (e.key === 'Escape') {
        e.preventDefault();
        cancel();
      }
    }
    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => window.removeEventListener('keydown', handleWindowKeydown, true);
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop" onclick={cancel} role="presentation">
  <div
    class="dialog-modal"
    onclick={(e) => e.stopPropagation()}
    role="dialog"
    aria-modal="true"
    aria-label="Sign in to the git remote"
    tabindex="-1"
    data-testid="git-sign-in-dialog"
  >
    <div class="header">
      <KeyRound size={18} class="icon" />
      <span class="title" data-testid="git-sign-in-title">Sign in to {#if authState.remote}<span class="host">{authState.remote.host}</span>{:else}the remote{/if}</span>
    </div>

    <form class="body" onsubmit={(e) => { e.preventDefault(); submit(); }}>
      {#if authState.remote}
        <p class="remote">
          <span class="field-label">Remote</span>
          <span class="mono" data-testid="git-sign-in-remote">{authState.remote.url}</span>
        </p>
      {/if}
      {#if authState.question?.rejected}
        <p class="error-msg" role="alert">The server refused that user name and token.</p>
      {/if}
      <p class="hint" data-testid="git-sign-in-message">{authState.question?.message}</p>
      <label class="field">
        <span class="field-label">User name</span>
        <input type="text" bind:value={username} bind:this={usernameInput} autocomplete="username" spellcheck="false" data-testid="git-sign-in-username" />
      </label>
      <label class="field">
        <span class="field-label">Personal access token</span>
        <input type="password" bind:value={token} bind:this={tokenInput} autocomplete="off" data-testid="git-sign-in-token" />
      </label>
      <p class="hint">Stored in the system credential store once the {authState.action.toLowerCase() || 'operation'} works.</p>
      <button type="submit" hidden aria-hidden="true" tabindex="-1"></button>
    </form>

    <div class="dialog-footer">
      <div class="shortcuts"><span><kbd>esc</kbd> to cancel</span></div>
      <div class="buttons">
        <button type="button" class="secondary-btn" onclick={cancel}>Cancel</button>
        <button type="button" class="primary-btn" onclick={submit} disabled={!canSubmit} data-testid="git-sign-in-submit">
          Sign in and {authState.action.toLowerCase() || 'retry'}
        </button>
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
    /* The dialog fits the visible screen (phones too): a capped top gap, room below. */
    padding: min(15dvh, 6rem) 16px 16px;
    z-index: 1100;
  }
  .dialog-modal {
    width: 100%;
    max-width: 480px;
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
    gap: 0.9rem;
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
  }
  .body p {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .header .title .host {
    text-transform: none;
    letter-spacing: normal;
    color: var(--fg);
  }
  .remote {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .remote .mono {
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.85rem;
    overflow-wrap: anywhere;
  }
  .hint {
    font-size: 0.85rem;
    color: var(--muted-foreground);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .field-label {
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--muted-foreground);
    text-transform: uppercase;
  }
  input {
    min-width: 0;
    padding: 0.45rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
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
  .buttons {
    display: flex;
    gap: 0.5rem;
  }
  .shortcuts {
    font-size: 0.75rem;
    color: var(--muted-foreground);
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
  .primary-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
