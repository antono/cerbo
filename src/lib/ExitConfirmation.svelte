<script lang="ts">
  /**
   * The exit prompt of `Ctrl+Q` and the close button (spec
   * `application-lifecycle`). After "Quit", a git-backed vault's uncommitted
   * changes are committed (`Cerbo-Trigger: exit`) before the app ends; while
   * that runs the prompt stays, and when it fails the prompt shows why and
   * offers "Quit anyway" or "Cancel". The changes then stay uncommitted.
   */
  import { onMount } from 'svelte';
  import { app, exitNow, listUnsavedTemporary, quitApp, saveTemporary } from './stores.svelte';
  import TemporaryQuitList from './TemporaryQuitList.svelte';
  import type { UnsavedTemporary } from './temporary';
  import { refreshGitStatus } from './git.svelte';
  import { EXIT_COMMIT_FAILED, QUIT_PROMPT } from './window-chrome';
  import ConfirmationDialog from './ConfirmationDialog.svelte';

  let { onClose }: { onClose: () => void } = $props();

  // Temporary objects of every vault, not saved yet (spec
  // `application-lifecycle`, "Quit lists unsaved temporary objects"): listed
  // with a "Save to Vault" button each. What is not saved is deleted at exit.
  let temporary = $state<UnsavedTemporary[]>([]);
  let savingUuid = $state<string | null>(null);

  onMount(() => {
    void listUnsavedTemporary().then((list) => (temporary = list));
  });

  async function saveRow(row: UnsavedTemporary) {
    if (savingUuid) return;
    savingUuid = row.uuid;
    try {
      await saveTemporary(row.uuid, row.vaultId);
      temporary = temporary.map((t) => (t.uuid === row.uuid ? { ...t, saved: true, error: null } : t));
    } catch (e) {
      const message = typeof e === 'object' && e !== null && 'message' in e ? String((e as { message: unknown }).message) : String(e);
      temporary = temporary.map((t) => (t.uuid === row.uuid ? { ...t, error: message } : t));
    } finally {
      savingUuid = null;
    }
  }

  let step = $state<'ask' | 'committing' | 'failed'>('ask');
  let failure = $state('');
  /** No answer came in time: the commit may still complete. */
  let uncertain = $state(false);

  async function confirm() {
    if (step === 'failed') {
      await exitNow();
      return;
    }
    if (step !== 'ask') return;
    step = 'committing';
    const outcome = await quitApp();
    if (!outcome.ok) {
      failure = outcome.message;
      uncertain = outcome.uncertain;
      step = 'failed';
      // The indicator shows what is committed now, should the commit still
      // land.
      if (uncertain && app.activeVaultId) void refreshGitStatus(app.activeVaultId);
    }
  }

  function close() {
    // The commit runs at most 10 seconds and then exits or fails: the prompt
    // stays until then.
    if (step === 'committing') return;
    onClose();
  }
</script>

{#snippet temporaryList()}
  <TemporaryQuitList objects={temporary} {savingUuid} onSave={(row) => void saveRow(row)} />
{/snippet}

{#key step}
  {#if step === 'failed'}
    <ConfirmationDialog
      title={uncertain ? EXIT_COMMIT_FAILED.uncertainTitle : EXIT_COMMIT_FAILED.title}
      message={EXIT_COMMIT_FAILED.message(failure, uncertain)}
      confirmLabel={EXIT_COMMIT_FAILED.confirmLabel}
      onClose={close}
      onConfirm={confirm}
    />
  {:else}
    <ConfirmationDialog
      title={QUIT_PROMPT.title}
      message={step === 'committing' ? QUIT_PROMPT.committing : QUIT_PROMPT.message}
      confirmLabel={step === 'committing' ? 'Quitting…' : QUIT_PROMPT.confirmLabel}
      confirmDisabled={step === 'committing'}
      confirmTestid="quit-confirm"
      cancelTestid="quit-cancel"
      onClose={close}
      onConfirm={confirm}
      children={temporary.length > 0 && step === 'ask' ? temporaryList : undefined}
    />
  {/if}
{/key}
