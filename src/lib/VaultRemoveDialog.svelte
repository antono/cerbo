<script lang="ts">
  /**
   * "Remove from list" confirmation for vaults (spec `vault-management`,
   * "Remove a vault from the desktop"): one vault from the vault selector, the
   * command palette or Vault info, or every vault whose folder is gone.
   * Removing only unregisters: the vault's files are never touched.
   */
  import { app, cancelRemoveVaults, removeVaults, setError } from './stores.svelte';
  import { removeVaultMessage } from './vault-remove';
  import ConfirmationDialog from './ConfirmationDialog.svelte';

  let removing = $state(false);

  const pending = $derived(app.confirmRemoveVault);
  const message = $derived(
    pending
      ? removeVaultMessage(
          app.vaults.filter((v) => pending.ids.includes(v.id)),
          new Set(app.missingVaultIds),
        )
      : '',
  );

  async function confirm() {
    removing = true;
    try {
      await removeVaults();
    } catch (e) {
      setError(String(e));
      app.confirmRemoveVault = null;
    } finally {
      removing = false;
    }
  }
</script>

{#if pending}
  <ConfirmationDialog
    title={pending.ids.length === 1 ? 'Remove vault from list?' : `Remove ${pending.ids.length} vaults from list?`}
    {message}
    confirmLabel={removing ? 'Removing…' : 'Remove'}
    confirmDisabled={removing}
    onClose={cancelRemoveVaults}
    onConfirm={confirm}
  />
{/if}
