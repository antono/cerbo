<script lang="ts">
  /**
   * The exit prompt of `Ctrl+Q` and the close button (spec
   * `application-lifecycle`). After "Quit", a git-backed vault's uncommitted
   * changes are committed (`Cerbo-Trigger: exit`) before the app ends; while
   * that runs the prompt stays, and when it fails the prompt shows why and
   * offers "Quit anyway" or "Cancel". The changes then stay uncommitted.
   */
  import { app, exitNow, quitApp } from './stores.svelte';
  import { refreshGitStatus } from './git.svelte';
  import { EXIT_COMMIT_FAILED, QUIT_PROMPT } from './window-chrome';
  import ConfirmationDialog from './ConfirmationDialog.svelte';

  let { onClose }: { onClose: () => void } = $props();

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
      onClose={close}
      onConfirm={confirm}
    />
  {/if}
{/key}
