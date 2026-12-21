<script lang="ts">
  /**
   * A move (or a folder rename) that was cut short (`move.toml`; spec
   * `vault-storage`, "Move a vault"): a bar under the toolbar with "Finish
   * move", whichever vault is open, since until it is finished its vault may
   * not open at all.
   */
  import { HardDrive } from 'lucide-svelte';
  import { app, finishPendingMove } from './stores.svelte';

  const pending = $derived(app.pendingMove);
  const pendingName = $derived(pending ? (app.vaults.find((v) => v.id === pending.id)?.name ?? pending.id) : '');
</script>

{#if pending}
  <div class="move-offer" role="status" data-testid="move-pending" data-vault={pending.id}>
    <HardDrive size={16} class="icon" />
    <div class="text">
      <span class="title">The move of “{pendingName}” was cut short</span>
      <span class="paths">
        It goes from <code data-testid="move-pending-from">{pending.from}</code> to
        <code data-testid="move-pending-to">{pending.to}</code>. Finish it here or with
        <code>cerbo vault move {pending.id}</code>.
      </span>
      {#if app.pendingMoveBusy}
        <span class="busy">Moving…</span>
      {/if}
      {#if app.pendingMoveError}
        <span class="error" role="alert" data-testid="move-pending-error">{app.pendingMoveError}</span>
      {/if}
    </div>
    <div class="actions">
      <button type="button" class="primary-btn" data-testid="move-pending-finish" disabled={app.pendingMoveBusy} onclick={() => finishPendingMove()}>Finish move</button>
    </div>
  </div>
{/if}

<style>
  .move-offer {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.5rem 1rem;
    border-bottom: 1px solid var(--border);
    background: var(--sidebar-bg);
    font-size: 0.85rem;
    flex-shrink: 0;
  }
  .move-offer :global(.icon) {
    flex-shrink: 0;
    color: var(--muted-foreground);
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    flex: 1;
    min-width: 0;
  }
  .title {
    font-weight: 600;
  }
  .paths,
  .busy {
    color: var(--muted-foreground);
    overflow-wrap: anywhere;
  }
  .error {
    color: #ef4444;
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    gap: 0.5rem;
    flex-shrink: 0;
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  .primary-btn,
  .secondary-btn {
    padding: 0.35rem 0.8rem;
    border-radius: var(--radius, 8px);
    cursor: pointer;
    font: inherit;
    font-size: 0.85rem;
  }
  .primary-btn {
    border: none;
    background: var(--primary);
    color: var(--primary-foreground);
  }
  .secondary-btn {
    border: 1px solid var(--border);
    background: var(--bg);
    color: var(--fg);
  }
  .primary-btn:disabled,
  .secondary-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
