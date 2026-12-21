<script lang="ts">
  /**
   * The name and email commits are made with. Opens by itself before a
   * commit, sync or migration when none is set (git-identity.svelte.ts), or
   * from "Git name and email" in the menu. Saved as Cerbo's own identity in
   * `git.toml`; git config, where there is one, still comes first.
   */
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { UserRound, X } from 'lucide-svelte';
  import { IS_MOBILE } from './platform';
  import { answerIdentity, identityState, type GitIdentity } from './git-identity.svelte';
  import { errorText } from './git-status';

  let name = $state('');
  let email = $state('');
  let saving = $state(false);
  let error = $state('');
  let nameInput = $state<HTMLInputElement | null>(null);

  const canSave = $derived(!saving && name.trim() !== '' && /^[^@\s]+@[^@\s]+$/.test(email.trim()));
  const asked = identityState.action !== '';

  async function save() {
    if (!canSave) return;
    saving = true;
    error = '';
    try {
      await invoke('git_identity_set', { name: name.trim(), email: email.trim() });
      answerIdentity(true);
    } catch (e) {
      error = errorText(e);
    } finally {
      saving = false;
    }
  }

  function cancel() {
    if (!saving) answerIdentity(false);
  }

  onMount(() => {
    invoke<GitIdentity | null>('git_identity')
      .then((current) => {
        if (current && !name && !email) {
          name = current.name;
          email = current.email;
        }
      })
      .catch(() => {});
    nameInput?.focus();
    function handleWindowKeydown(e: KeyboardEvent) {
      e.stopPropagation();
      if (e.key === 'Escape') {
        e.preventDefault();
        cancel();
      }
    }
    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => {
      window.removeEventListener('keydown', handleWindowKeydown, true);
      // Closed some other way (all dialogs closed): the waiting operation is cancelled.
      answerIdentity(false);
    };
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
    aria-label="Git name and email"
    tabindex="-1"
    data-testid="git-identity-dialog"
  >
    <div class="header">
      <UserRound size={18} class="icon" />
      <span class="title">Git name and email</span>
      {#if IS_MOBILE}
        <button type="button" class="close-btn" onclick={cancel} aria-label="Close"><X size={18} /></button>
      {/if}
    </div>

    <form class="body" onsubmit={(e) => { e.preventDefault(); void save(); }}>
      {#if asked}
        <p class="hint">Before the {identityState.action}, give the name and email Cerbo puts on commits. Anyone who can see the repository sees them.</p>
      {:else}
        <p class="hint">The name and email Cerbo puts on commits. Git's own settings, where you have them, come first.</p>
      {/if}
      <label class="field">
        <span class="field-label">Name</span>
        <input type="text" bind:value={name} bind:this={nameInput} autocomplete="name" data-testid="git-identity-name" />
      </label>
      <label class="field">
        <span class="field-label">Email</span>
        <input type="email" bind:value={email} autocomplete="email" spellcheck="false" autocapitalize="off" data-testid="git-identity-email" />
      </label>
      {#if error}
        <p class="error-msg" role="alert">{error}</p>
      {/if}
      <button type="submit" hidden aria-hidden="true" tabindex="-1"></button>
    </form>

    <div class="dialog-footer">
      <div class="shortcuts"><span><kbd>esc</kbd> to cancel</span></div>
      <div class="actions">
        <button type="button" class="secondary-btn" onclick={cancel}>Cancel</button>
        <button type="button" class="primary-btn" onclick={save} disabled={!canSave} data-testid="git-identity-save">
          {asked ? `Save and ${identityState.action}` : 'Save'}
        </button>
      </div>
    </div>
  </div>
</div>

<style>
  .modal-backdrop {
    z-index: 1150;
  }
  .header .title {
    flex: 1;
  }
  .close-btn {
    display: flex;
    padding: 0.25rem;
    border: none;
    background: none;
    color: var(--muted-foreground);
    cursor: pointer;
  }
  .body p {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
