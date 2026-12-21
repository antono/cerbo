<script lang="ts">
  /**
   * "Add vault from git" (spec `vault-git`, "Add a vault by cloning"): the
   * repository URL, a missing or empty folder and a name. Without a folder
   * the vault goes into Cerbo's vault storage, as `<slug>.cerbo` named from
   * the URL or the name (specs `vault-storage`, "Clone into storage", and
   * `vault-folder-name`); the dialog shows that folder, and warns when the
   * repository is not named `<slug>.cerbo.git`. A folder given must end in
   * `.cerbo`. A private
   * repository asks for a user name and token in the dialog (spec
   * `vault-git-credentials`, "Asking for credentials"); they are stored once
   * the clone worked. An empty repository asks before a new vault is made in
   * it. An old-layout vault opens with the migration dialog.
   */
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { open } from '@tauri-apps/plugin-dialog';
  import { homeDir } from '@tauri-apps/api/path';
  import { GitBranch } from 'lucide-svelte';
  import { IS_MOBILE } from './platform';
  import { askSsh, sshState } from './git-auth.svelte';
  import { loadVaults, openVault, setError } from './stores.svelte';
  import RemoteUrlField from './RemoteUrlField.svelte';
  import { Progress } from '#lib/components/ui/progress/index.js';
  import { Spinner } from '#lib/components/ui/spinner/index.js';
  import { hasVaultSuffix, VAULT_SUFFIX } from './vault-storage';
  import {
    cloneFolderName,
    cloneNotice,
    cloneUrlWarning,
    cloneVault,
    defaultCloneName,
    formProblem,
    joinPath,
    mergeProgress,
    percent,
    progressText,
    repoName,
    STAGE_LABELS,
    type CloneAnswer,
    type CloneProgress,
  } from './clone-vault';

  let { onClose }: { onClose: () => void } = $props();

  type Step = 'form' | 'credentials' | 'confirmInit';
  let step = $state<Step>('form');
  let url = $state('');
  let path = $state('');
  let name = $state('');
  let nameEdited = $state(false);
  let username = $state('');
  let token = $state('');
  let authMessage = $state('');
  let busy = $state(false);
  // How far the running clone got (spec "Clone progress"); each try starts over.
  let progress = $state<CloneProgress | null>(null);
  const progressPercent = $derived(progress ? percent(progress) : null);
  let error = $state('');
  let urlInput = $state<HTMLInputElement | null>(null);
  // Cerbo's vault storage, where the clone goes when no folder is given.
  let storage = $state('');
  let usernameInput = $state<HTMLInputElement | null>(null);

  const shownName = $derived(nameEdited ? name : defaultCloneName(url, path));
  const folder = $derived(cloneFolderName(url, shownName));
  const urlWarning = $derived(url.trim() && formProblem(url) === null ? cloneUrlWarning(url) : null);
  const problem = $derived(
    formProblem(url) ?? (path.trim() && !hasVaultSuffix(path) ? `The folder name must end in ${VAULT_SUFFIX}.` : null),
  );
  const canSubmit = $derived(
    !busy && problem === null && (step !== 'credentials' || (username.trim() !== '' && token !== '')),
  );

  async function chooseFolder() {
    const selected = await open({ directory: true, multiple: false, defaultPath: await homeDir() });
    if (!selected || typeof selected !== 'string') return;
    path = joinPath(selected, cloneFolderName(url) ?? repoName(url));
  }

  async function run(initEmpty = false, ssh: { passphrase?: string; trustHost?: string } = {}) {
    if (!canSubmit && !(initEmpty && !busy)) return;
    busy = true;
    error = '';
    progress = null;
    let answer: CloneAnswer;
    try {
      answer = await cloneVault(
        invoke,
        {
          url,
          path,
          name: shownName,
          initEmpty,
          username: username || undefined,
          token: token || undefined,
          ...ssh,
        },
        (p) => (progress = mergeProgress(progress, p)),
      );
    } catch (e) {
      error = String(e);
      busy = false;
      progress = null;
      return;
    }
    busy = false;
    progress = null;
    switch (answer.status) {
      case 'authRequired':
        step = 'credentials';
        authMessage = answer.message;
        token = '';
        queueMicrotask(() => usernameInput?.focus());
        return;
      // An SSH remote (change `add-ssh-remotes`): ask in the SSH dialog,
      // then clone again with the answer; cancelling leaves the form as it is.
      case 'sshPassphraseRequired': {
        const passphrase = await askSsh('Clone').passphrase({ key: answer.key, wrong: answer.wrong, message: answer.message });
        if (passphrase) await run(initEmpty, { passphrase });
        else error = answer.message;
        return;
      }
      case 'sshHostUnknown': {
        if (await askSsh('Clone').trustHost(answer.hostKey, answer.message)) {
          await run(initEmpty, { trustHost: answer.hostKey.fingerprint });
        } else error = answer.message;
        return;
      }
      case 'emptyRepository':
        step = 'confirmInit';
        return;
      case 'cloned':
      case 'oldLayout': {
        token = '';
        const notice = cloneNotice(answer);
        onClose();
        await loadVaults();
        // An old-layout vault shows the migration dialog instead of opening.
        await openVault(answer.vault.id);
        if (notice) setError(notice);
        return;
      }
    }
  }

  function back() {
    if (busy) return;
    step = 'form';
    error = '';
  }

  onMount(() => {
    urlInput?.focus();
    invoke<string>('vault_storage_dir')
      .then((dir) => (storage = dir))
      .catch(() => {});
    function handleWindowKeydown(e: KeyboardEvent) {
      // The SSH dialog on top answers its own keys.
      if (sshState.passphrase || sshState.host) return;
      e.stopPropagation();
      if (e.key === 'Escape' && !busy) {
        e.preventDefault();
        onClose();
      }
    }
    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => window.removeEventListener('keydown', handleWindowKeydown, true);
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop" onclick={() => !busy && onClose()} role="presentation">
  <div
    class="dialog-modal clone-vault"
    onclick={(e) => e.stopPropagation()}
    role="dialog"
    aria-modal="true"
    aria-label="Add vault from git"
    tabindex="-1"
    data-testid="clone-vault-dialog"
  >
    <div class="header">
      <GitBranch size={18} class="icon" />
      <span class="title">Add vault from git</span>
    </div>

    <form class="body" onsubmit={(e) => { e.preventDefault(); void run(); }}>
      {#if step === 'confirmInit'}
        <p data-testid="clone-empty-repository">
          The repository is empty. Cerbo can create a new vault
          {#if path.trim()}in <code>{path}</code>{:else}in its vault storage{/if}, with this repository as its
          remote. Nothing is committed until you commit.
        </p>
      {:else}
        <p class="hint">
          Clone a vault repository into Cerbo's vault storage, or into a folder that is missing or empty. Its
          attachments are downloaded too.
        </p>
        <div class="field">
          <label class="field-label" for="clone-url">Repository URL</label>
          <RemoteUrlField id="clone-url" bind:value={url} bind:input={urlInput} disabled={busy || step === 'credentials'} testid="clone-url" />
          {#if urlWarning}
            <span class="hint" data-testid="clone-url-warning">{urlWarning}</span>
          {/if}
        </div>
        <!-- A phone clones into Cerbo's storage, inside the app's own storage. -->
        {#if !IS_MOBILE}
          <label class="field">
            <span class="field-label">Folder <span class="optional">(optional)</span></span>
            <div class="row">
              <input
                type="text"
                placeholder="Cerbo's vault storage"
                bind:value={path}
                disabled={busy || step === 'credentials'}
                autocomplete="off"
                spellcheck="false"
                data-testid="clone-path"
              />
              <button type="button" class="secondary-btn" onclick={chooseFolder} disabled={busy || step === 'credentials'}>Choose…</button>
            </div>
            {#if !path.trim() && storage}
              <span class="hint" data-testid="clone-storage">
                Leave empty to keep the vault in <code>{storage}</code>{#if folder}, as <code data-testid="clone-folder">{folder}</code>{/if}
              </span>
            {/if}
            {#if path.trim() && !hasVaultSuffix(path)}
              <span class="hint" data-testid="clone-path-problem">The folder name must end in <code>{VAULT_SUFFIX}</code>.</span>
            {/if}
          </label>
        {/if}
        <label class="field">
          <span class="field-label">Name</span>
          <input
            type="text"
            value={shownName}
            oninput={(e) => { name = (e.target as HTMLInputElement).value; nameEdited = true; }}
            disabled={busy || step === 'credentials'}
            autocomplete="off"
            data-testid="clone-name"
          />
        </label>

        {#if step === 'credentials'}
          <div class="credentials" data-testid="clone-credentials">
            <p class="hint">
              {authMessage}
            </p>
            <label class="field">
              <span class="field-label">User name</span>
              <input type="text" bind:value={username} bind:this={usernameInput} disabled={busy} autocomplete="username" spellcheck="false" data-testid="clone-username" />
            </label>
            <label class="field">
              <span class="field-label">Personal access token</span>
              <input type="password" bind:value={token} disabled={busy} autocomplete="off" data-testid="clone-token" />
            </label>
            <p class="hint">Stored in the system credential store once the clone works.</p>
          </div>
        {/if}
      {/if}

      {#if busy}
        <div class="clone-progress" role="status" aria-live="polite" data-testid="clone-progress">
          <div class="clone-stage">
            {#if progressPercent === null}
              <Spinner data-testid="clone-spinner" />
            {/if}
            <span data-testid="clone-stage">{progress ? STAGE_LABELS[progress.stage] : 'Connecting'}…</span>
          </div>
          {#if progress && progressPercent !== null}
            <Progress value={progressPercent} max={100} aria-label="Clone progress" data-testid="clone-bar" />
            <div class="clone-counts" data-testid="clone-counts">{progressText(progress)}</div>
          {:else if progress && progressText(progress)}
            <div class="clone-counts" data-testid="clone-counts">{progressText(progress)}</div>
          {/if}
        </div>
      {/if}
      {#if error}
        <div class="error-msg" role="alert" data-testid="clone-error">{error}</div>
      {/if}
      <!-- Enter in a field submits the form. -->
      <button type="submit" hidden aria-hidden="true" tabindex="-1"></button>
    </form>

    <div class="dialog-footer">
      <div class="shortcuts"><span><kbd>esc</kbd> to cancel</span></div>
      <div class="buttons">
        {#if step === 'form'}
          <button type="button" class="secondary-btn" onclick={onClose} disabled={busy}>Cancel</button>
          <button type="button" class="primary-btn" onclick={() => run()} disabled={!canSubmit} data-testid="clone-submit">Clone</button>
        {:else if step === 'credentials'}
          <button type="button" class="secondary-btn" onclick={back} disabled={busy}>Back</button>
          <button type="button" class="primary-btn" onclick={() => run()} disabled={!canSubmit} data-testid="clone-submit">Sign in and clone</button>
        {:else}
          <button type="button" class="secondary-btn" onclick={back} disabled={busy}>Back</button>
          <button type="button" class="primary-btn" onclick={() => run(true)} disabled={busy} data-testid="clone-init-confirm">Create vault</button>
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .clone-progress {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 12px;
    font-size: 0.875rem;
  }
  .clone-stage {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .clone-counts {
    color: var(--muted-foreground);
    font-variant-numeric: tabular-nums;
  }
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
    max-width: 540px;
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
  .optional {
    font-weight: 400;
    text-transform: none;
  }
  .hint code {
    overflow-wrap: anywhere;
  }
  .row {
    display: flex;
    gap: 0.5rem;
  }
  input {
    flex: 1;
    min-width: 0;
    padding: 0.45rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: var(--radius, 8px);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
  }
  .credentials {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding-top: 0.6rem;
    border-top: 1px solid var(--border);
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
  .secondary-btn:disabled,
  .primary-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .message {
    font-size: 0.85rem;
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
