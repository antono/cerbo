<script lang="ts">
  /**
   * SSH questions for a Sync, a Fetch or a clone over an SSH remote (change
   * `add-ssh-remotes`; spec `vault-git-credentials`, "Key passphrase", "SSH
   * host key check"): the passphrase of an encrypted key file, or whether to
   * trust a host that is not in `~/.ssh/known_hosts` yet, shown with its key
   * fingerprint. cerboid keeps a passphrase that worked in memory until it
   * exits and adds a trusted host to `known_hosts`; the passphrase field is
   * cleared whenever the dialog closes.
   */
  import { onMount } from 'svelte';
  import { KeyRound, ShieldQuestion } from 'lucide-svelte';
  import { answerPassphrase, answerTrust, sshState } from './git-auth.svelte';

  let passphrase = $state('');
  let passphraseInput = $state<HTMLInputElement | null>(null);
  let trustButton = $state<HTMLButtonElement | null>(null);

  const keyName = $derived(sshState.passphrase?.key.split(/[/\\]/).pop() ?? '');
  const hostName = $derived(
    sshState.host ? (sshState.host.key.port === 22 ? sshState.host.key.host : `${sshState.host.key.host}:${sshState.host.key.port}`) : '',
  );

  function submit() {
    if (sshState.passphrase) {
      if (passphrase === '') return;
      const answer = passphrase;
      passphrase = '';
      answerPassphrase(answer);
    } else if (sshState.host) {
      answerTrust(true);
    }
  }

  function cancel() {
    passphrase = '';
    if (sshState.passphrase) answerPassphrase(null);
    if (sshState.host) answerTrust(false);
  }

  onMount(() => {
    if (sshState.passphrase) passphraseInput?.focus();
    else trustButton?.focus();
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
  {#if sshState.passphrase}
    <div
      class="dialog-modal"
      onclick={(e) => e.stopPropagation()}
      role="dialog"
      aria-modal="true"
      aria-label="SSH key passphrase"
      tabindex="-1"
      data-testid="ssh-passphrase-dialog"
    >
      <div class="header">
        <KeyRound size={18} class="icon" />
        <span class="title">Unlock SSH key <span class="host">{keyName}</span></span>
      </div>
      <form class="body" onsubmit={(e) => { e.preventDefault(); submit(); }}>
        <p class="remote">
          <span class="field-label">Key file</span>
          <span class="mono" data-testid="ssh-passphrase-key">{sshState.passphrase.key}</span>
        </p>
        {#if sshState.passphrase.wrong}
          <p class="error-msg" role="alert" data-testid="ssh-passphrase-wrong">That passphrase was wrong.</p>
        {/if}
        <label class="field">
          <span class="field-label">Passphrase</span>
          <input type="password" bind:value={passphrase} bind:this={passphraseInput} autocomplete="off" data-testid="ssh-passphrase-input" />
        </label>
        <p class="hint">Kept in memory until Cerbo's background service stops, never written to disk. Loading the key into ssh-agent avoids this question.</p>
        <button type="submit" hidden aria-hidden="true" tabindex="-1"></button>
      </form>
      <div class="dialog-footer">
        <div class="shortcuts"><span><kbd>esc</kbd> to cancel</span></div>
        <div class="actions">
          <button type="button" class="secondary-btn" onclick={cancel} data-testid="ssh-passphrase-cancel">Cancel</button>
          <button type="button" class="primary-btn" onclick={submit} disabled={passphrase === ''} data-testid="ssh-passphrase-submit">
            Unlock and {sshState.action.toLowerCase() || 'retry'}
          </button>
        </div>
      </div>
    </div>
  {:else if sshState.host}
    <div
      class="dialog-modal"
      onclick={(e) => e.stopPropagation()}
      role="dialog"
      aria-modal="true"
      aria-label="Trust SSH host"
      tabindex="-1"
      data-testid="ssh-host-dialog"
    >
      <div class="header">
        <ShieldQuestion size={18} class="icon" />
        <span class="title">New SSH host <span class="host" data-testid="ssh-host-name">{hostName}</span></span>
      </div>
      <div class="body">
        <p>Cerbo has not connected to this server before. Check that the fingerprint matches the one your forge publishes before you trust it.</p>
        <p class="remote">
          <span class="field-label">{sshState.host.key.key_type} key fingerprint</span>
          <span class="mono" data-testid="ssh-host-fingerprint">{sshState.host.key.fingerprint}</span>
        </p>
        <p class="hint">Trusting it adds the key to ~/.ssh/known_hosts. If the key later changes, Cerbo refuses to connect.</p>
      </div>
      <div class="dialog-footer">
        <div class="shortcuts"><span><kbd>esc</kbd> to cancel</span></div>
        <div class="actions">
          <button type="button" class="secondary-btn" onclick={cancel} data-testid="ssh-host-cancel">Cancel</button>
          <button type="button" class="primary-btn" bind:this={trustButton} onclick={submit} data-testid="ssh-host-trust">
            Trust and {sshState.action.toLowerCase() || 'connect'}
          </button>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  /* The SSH question can open over another dialog (a clone, a sync). */
  .modal-backdrop {
    z-index: 1100;
  }
  .body p {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .remote {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .mono {
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.85rem;
    overflow-wrap: anywhere;
  }
</style>
