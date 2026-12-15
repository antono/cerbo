<script lang="ts">
  /**
   * Migration dialog (spec `vault-layout-migration`, "Migration offered in the
   * desktop app"): shown instead of the vault when it still has the old
   * `.cerbo/` layout. Migrate moves it to the flat layout and opens it; Cancel
   * changes nothing and leaves the vault closed. A vault that shares its folder
   * or repository with other files gets the warnings and the advice to move it
   * into a folder of its own, and Migrate waits for the user to confirm.
   *
   * A vault in a folder of its own with no repository is also offered
   * "Create repository and migrate" (spec "Safety commit before migration"):
   * a repository at the vault root, a commit of the old layout, the
   * migration, then its commit. Migrate alone creates no repository. A vault
   * that already is its own repository is offered "Commit and migrate", the
   * same two commits on its branch; Migrate alone commits nothing, so it still
   * works when git cannot commit (no author, a HEAD that cannot be put on a
   * branch). A shared vault gets neither: Migrate and Cancel only.
   *
   * A vault made by a Cerbo from before 30 November 2026 cannot be migrated
   * (its pages use addresses nothing reads now): the dialog says so, advises
   * importing its notes again, and offers Cancel only.
   */
  import { onMount } from 'svelte';
  import { app, cancelMigration, runMigration } from './stores.svelte';
  import {
    canCreateRepository,
    canMigrate as migratable,
    commitsAroundMigrate,
    migrationNotices,
    needsConfirmation,
    rootFilesSentence,
  } from './vault-migration';

  const prompt = $derived(app.migration);
  const check = $derived(prompt?.check);
  const tooOld = $derived(check?.tooOld ?? null);
  const offerMigrate = $derived(check ? migratable(check) : false);
  const notices = $derived(check && offerMigrate ? migrationNotices(check) : []);
  const mustConfirm = $derived(check ? needsConfirmation(check) : false);
  const offerRepository = $derived(check ? canCreateRepository(check) : false);
  const commitsAround = $derived(check ? commitsAroundMigrate(check) : false);
  const vaultName = $derived(app.vaults.find((v) => v.id === prompt?.vaultId)?.name ?? check?.path ?? '');

  let confirmed = $state(false);
  let migrating = $state<false | 'plain' | 'git'>(false);
  /** The git button: "Create repository and migrate" or "Commit and migrate". */
  const offerGit = $derived(offerRepository || commitsAround);
  let error = $state<string | null>(null);
  let modalEl = $state<HTMLElement | null>(null);

  const canMigrate = $derived(offerMigrate && !migrating && (!mustConfirm || confirmed));

  /** `git`: commit the old state first and the migration after. */
  async function migrate(git: boolean) {
    if (!canMigrate) return;
    migrating = git ? 'git' : 'plain';
    error = null;
    try {
      await runMigration(git);
    } catch (e) {
      error = String(e);
    } finally {
      migrating = false;
    }
  }

  function cancel() {
    if (migrating) return;
    cancelMigration();
  }

  onMount(() => {
    modalEl?.focus();
    // The dialog owns the keyboard while it is open: no app hotkey runs
    // behind it. Escape cancels; Enter runs the primary action when allowed.
    function handleWindowKeydown(e: KeyboardEvent) {
      // The identity dialog asked from here answers its own keys.
      if (app.showGitIdentity) return;
      const target = e.target as HTMLElement | null;
      e.stopPropagation();
      if (e.key === 'Escape') {
        e.preventDefault();
        cancel();
      } else if (e.key === 'Enter' && target?.tagName !== 'BUTTON' && target?.tagName !== 'INPUT') {
        e.preventDefault();
        void migrate(offerGit);
      }
    }
    window.addEventListener('keydown', handleWindowKeydown, true);
    return () => window.removeEventListener('keydown', handleWindowKeydown, true);
  });
</script>

{#if prompt && check}
  <div class="modal-backdrop" role="presentation">
    <div
      class="migration-modal"
      role="dialog"
      aria-modal="true"
      aria-labelledby="migration-title"
      tabindex="-1"
      data-testid="migration-dialog"
      bind:this={modalEl}
    >
      <div class="modal-content">
        <h3 id="migration-title">Update the vault layout</h3>
        <p>
          <strong>{vaultName}</strong> uses the old layout, where Cerbo kept everything in a hidden
          <code>.cerbo/</code> folder. This version keeps vault data at the vault root, so other tools and
          a git host can read it.
        </p>
        <p class="path" title={check.path}>{check.path}</p>
        {#if tooOld}
          <p class="error" role="alert" data-testid="migration-too-old">
            This vault cannot be migrated: {tooOld}.
          </p>
        {:else}
          <p data-testid="migration-root-files">{rootFilesSentence(check)}</p>
        {/if}
        {#if offerRepository}
          <p data-testid="migration-git-offer">
            Cerbo can first create a git repository in the vault folder and commit the vault as it is now, then
            commit the migration, so the old layout stays one step back in history.
          </p>
        {:else if commitsAround}
          <p data-testid="migration-git-offer">
            This vault is a git repository: Commit and migrate commits its current state first, then the
            migration. Migrate alone commits nothing.
          </p>
        {/if}
        {#if check.resuming && offerMigrate}
          <p>An earlier migration of this vault was interrupted; Migrate finishes it.</p>
        {/if}

        {#if notices.length > 0}
          <ul class="notices" data-testid="migration-notices">
            {#each notices as notice (notice.kind)}
              <li data-kind={notice.kind}>{notice.text}</li>
            {/each}
          </ul>
          <label class="confirm">
            <input type="checkbox" bind:checked={confirmed} data-testid="migration-confirm" />
            I have read this and want to migrate the vault where it is
          </label>
        {/if}

        {#if error}
          <p class="error" role="alert" data-testid="migration-error">{error}</p>
        {/if}
      </div>

      <div class="modal-actions">
        <button
          class="btn {offerMigrate ? 'btn-ghost' : 'btn-primary'}"
          onclick={cancel}
          disabled={migrating !== false}
          data-testid="migration-cancel">Cancel</button
        >
        {#if offerMigrate}
        <button
          class="btn {offerGit ? 'btn-ghost' : 'btn-primary'}"
          onclick={() => migrate(false)}
          disabled={!canMigrate}
          data-testid="migration-migrate"
        >
          {migrating === 'plain' ? 'Migrating…' : 'Migrate'}
        </button>
        {#if offerGit}
          <button
            class="btn btn-primary"
            onclick={() => migrate(true)}
            disabled={!canMigrate}
            data-testid="migration-migrate-git"
          >
            {migrating === 'git' ? 'Migrating…' : offerRepository ? 'Create repository and migrate' : 'Commit and migrate'}
          </button>
        {/if}
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.4);
    backdrop-filter: blur(2px);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 1000;
    padding: 1rem;
  }

  .migration-modal {
    width: 100%;
    max-width: 520px;
    max-height: calc(100vh - 2rem);
    overflow-y: auto;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg, 12px);
    box-shadow: 0 10px 40px rgba(0, 0, 0, 0.2);
    display: flex;
    flex-direction: column;
    outline: none;
  }

  .modal-content {
    padding: 1.5rem;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  h3 {
    margin: 0;
    font-size: 1.25rem;
    font-weight: 700;
  }

  p {
    margin: 0;
    color: var(--muted-foreground);
    font-size: 0.95rem;
    line-height: 1.5;
  }

  .path {
    font-family: var(--font-mono, monospace);
    font-size: 0.85rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .notices {
    margin: 0;
    padding: 0.75rem 0.75rem 0.75rem 1.75rem;
    border: 1px solid #f59e0b;
    border-radius: var(--radius);
    background: rgba(245, 158, 11, 0.08);
    font-size: 0.9rem;
    line-height: 1.5;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }

  .confirm {
    display: flex;
    gap: 0.5rem;
    align-items: flex-start;
    font-size: 0.9rem;
  }

  .error {
    color: #dc2626;
    white-space: pre-wrap;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.75rem;
    padding: 1rem 1.5rem;
    background: var(--sidebar-bg);
    border-top: 1px solid var(--border);
  }

  .btn {
    padding: 0.5rem 1.25rem;
    border-radius: var(--radius);
    font-size: 0.9rem;
    font-weight: 600;
    cursor: pointer;
    border: 1px solid transparent;
  }

  .btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .btn-ghost {
    background: transparent;
    border-color: var(--border);
    color: var(--fg);
  }

  .btn-primary {
    background: var(--primary);
    color: var(--primary-foreground, #fff);
  }
</style>
