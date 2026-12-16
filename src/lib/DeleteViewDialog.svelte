<script lang="ts">
  /**
   * "Delete view" confirmation (spec `object-creation`, "Rename and delete a
   * view"). The view goes to the trash; its pages stay.
   */
  import { app, deleteView, setError } from './stores.svelte';
  import ConfirmationDialog from './ConfirmationDialog.svelte';

  let deleting = $state(false);

  const view = $derived(app.views.find((v) => v.uuid === app.confirmDeleteViewUuid));

  async function handleDelete() {
    const uuid = app.confirmDeleteViewUuid;
    if (!uuid) return;
    deleting = true;
    try {
      await deleteView(uuid);
      app.confirmDeleteViewUuid = null;
    } catch (e) {
      setError(String(e));
      app.confirmDeleteViewUuid = null;
    } finally {
      deleting = false;
    }
  }
</script>

<ConfirmationDialog
  title="Delete view?"
  message={`"${view?.title ?? app.confirmDeleteViewUuid}" goes to the trash. Its pages stay in the vault.`}
  confirmLabel={deleting ? 'Deleting…' : 'Delete'}
  confirmDisabled={deleting}
  onClose={() => { app.confirmDeleteViewUuid = null; }}
  onConfirm={handleDelete}
/>
