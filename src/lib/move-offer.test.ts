import { beforeEach, describe, expect, it, vi } from 'vitest';

// Spec `vault-storage`, "Desktop move offer": "Move" lets go of the vault
// (`release_vault`) while it moves, so no edit may be typed in that window —
// its save would fail and the reopen would drop it. The page view (and so the
// editor and its autosave) stays hidden from the leave-hook flush until the
// vault is open again.
const calls: string[] = [];
let moveFails = false;
const record = { id: 'vault-137', from: '/notes', to: '/storage/vault-137', state: 'placed' };
let pendingRecord: typeof record | null = null;
const state = await vi.hoisted(async () => ({ app: null as null | { loading: boolean; loadingMessage: string; moveOfferBusy: boolean } }));
vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (cmd: string) => {
    const app = state.app!;
    calls.push(`invoke ${cmd} loading=${app.loading}`);
    if (cmd === 'vault_move') {
      expect(app.loadingMessage).toBe('Moving vault…');
      expect(app.moveOfferBusy).toBe(true);
      if (moveFails) throw new Error('disk full');
      return { from: '/notes', to: '/storage/vault-137' };
    }
    if (cmd === 'vault_move_pending') return pendingRecord;
    if (cmd === 'vault_list') return { vaults: [{ id: 'vault-137', name: 'Notes', path: '/storage/vault-137' }], activeVaultId: null };
    if (cmd === 'state_load') return { vaultStates: {}, activeVaultId: 'vault-137' };
    // Stop the reopen early; what matters is what came before.
    if (cmd === 'vault_migration_check') throw new Error('stop here');
    return undefined;
  }),
}));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));
vi.mock('@tauri-apps/api/path', () => ({ homeDir: vi.fn() }));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ destroy: vi.fn() }) }));

const { answerMoveOffer, checkPendingMove, finishPendingMove, onEditorLeave, app } = await import('./stores.svelte');
state.app = app;

describe('Move in the move offer', () => {
  beforeEach(() => {
    calls.length = 0;
    moveFails = false;
    app.loading = false;
    app.moveOfferBusy = false;
    app.moveOfferError = null;
    app.moveOffer = { id: 'vault-137', from: '/notes', to: '/storage/vault-137' };
  });

  it('flushes the editor while the vault is open, then hides the page view until it is open again', async () => {
    // The page editor unregisters its hook when the hidden page view
    // unmounts it, so only the first flush reaches it.
    const stop = onEditorLeave(async () => {
      calls.push(`flush loading=${app.loading}`);
      stop();
    });
    await answerMoveOffer('move');
    expect(calls).toEqual([
      'flush loading=false',
      'invoke vault_move loading=true',
      'invoke vault_list loading=true',
      'invoke state_load loading=true',
      'invoke vault_migration_check loading=true',
    ]);
    expect(app.loading).toBe(false);
    expect(app.moveOfferBusy).toBe(false);
    expect(app.moveOffer).toBeNull();
  });

  it('keeps the page view hidden through a failed move too, and says why', async () => {
    moveFails = true;
    await answerMoveOffer('move');
    expect(calls[0]).toBe('invoke vault_move loading=true');
    expect(calls.every((c) => c.endsWith('loading=true'))).toBe(true);
    expect(app.loading).toBe(false);
    expect(app.moveOfferBusy).toBe(false);
    expect(app.moveOfferError).toContain('disk full');
  });

  it('looks for a move cut short after a failed move', async () => {
    moveFails = true;
    pendingRecord = record;
    await answerMoveOffer('move');
    expect(calls).toContain('invoke vault_move_pending loading=true');
    expect(app.pendingMove).toEqual(record);
    pendingRecord = null;
    app.pendingMove = null;
  });
});

// Spec `vault-storage`, "Move a vault": rerunning an interrupted move
// finishes it. A move cut off after the rename and before the registry update
// leaves the registry naming the old, missing folder: the vault cannot open
// and gets no move offer, so the window offers "Finish move" from `move.toml`.
describe('Finish move for a move cut short', () => {
  beforeEach(() => {
    calls.length = 0;
    moveFails = false;
    pendingRecord = record;
    app.loading = false;
    app.moveOfferBusy = true; // vault_move's mock checks it; the offer bar is not involved here
    app.pendingMove = null;
    app.pendingMoveBusy = false;
    app.pendingMoveError = null;
  });

  it('finds the record, reruns the move and opens the vault again', async () => {
    await checkPendingMove();
    expect(app.pendingMove).toEqual(record);
    calls.length = 0;
    await finishPendingMove();
    expect(calls).toEqual([
      'invoke vault_move loading=true',
      'invoke vault_list loading=true',
      'invoke state_load loading=true',
      'invoke vault_migration_check loading=true',
    ]);
    expect(app.pendingMove).toBeNull();
    expect(app.pendingMoveBusy).toBe(false);
    expect(app.loading).toBe(false);
  });

  it('keeps the record and says why when the move fails again', async () => {
    moveFails = true;
    await checkPendingMove();
    await finishPendingMove();
    expect(app.pendingMove).toEqual(record);
    expect(app.pendingMoveError).toContain('disk full');
    expect(app.pendingMoveBusy).toBe(false);
  });

  it('shows nothing when no move is pending', async () => {
    pendingRecord = null;
    await checkPendingMove();
    expect(app.pendingMove).toBeNull();
    await finishPendingMove();
    expect(calls).toEqual(['invoke vault_move_pending loading=false']);
  });
});
