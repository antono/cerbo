import { beforeEach, describe, expect, it, vi } from 'vitest';

// Spec `vault-folder-name`, "Required rename in the desktop app", and spec
// `vault-storage`, "Move a vault": a vault whose folder lacks `.cerbo` is
// renamed before it opens; a move cut short is finished from `move.toml`.
const calls: string[] = [];
let moveFails = false;
let renameNeeded = true;
const record = { id: 'vault-137', from: '/notes', to: '/storage/notes.cerbo', state: 'placed' };
const check = { id: 'vault-137', from: '/home/ann/Sync/Notes', to: '/home/ann/Sync/notes.cerbo' };
let pendingRecord: typeof record | null = null;
const state = await vi.hoisted(async () => ({ app: null as null | { loading: boolean } }));
vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (cmd: string, args?: Record<string, unknown>) => {
    const app = state.app!;
    calls.push(`invoke ${cmd} loading=${app.loading}`);
    if (cmd === 'vault_move' || cmd === 'vault_folder_rename' || cmd === 'vault_rename') {
      if (moveFails) throw new Error('disk full');
      if (cmd === 'vault_folder_rename') renameNeeded = false;
      if (cmd === 'vault_rename') return { id: 'vault-137', name: args?.name, previousName: 'Notes', from: '/a/notes.cerbo', to: '/a/ideas.cerbo' };
      return { from: '/notes', to: '/storage/notes.cerbo' };
    }
    if (cmd === 'vault_move_pending') return pendingRecord;
    if (cmd === 'vault_list') return { vaults: [{ id: 'vault-137', name: 'Notes', path: '/storage/notes.cerbo' }], activeVaultId: null };
    if (cmd === 'state_load') return { vaultStates: {}, activeVaultId: 'vault-137' };
    if (cmd === 'vault_migration_check' || cmd === 'vault_fetch_check') return null;
    if (cmd === 'vault_folder_check') return renameNeeded ? check : null;
    // Stop the open early; what matters is what came before.
    if (cmd === 'vault_open') throw new Error('stop here');
    return undefined;
  }),
}));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));
vi.mock('@tauri-apps/api/path', () => ({ homeDir: vi.fn() }));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ destroy: vi.fn() }) }));

const { cancelFolderRename, checkPendingMove, finishPendingMove, openVault, renameVault, runFolderRename, app } =
  await import('./stores.svelte');
state.app = app;

describe('Folder rename before a vault opens', () => {
  beforeEach(() => {
    calls.length = 0;
    moveFails = false;
    renameNeeded = true;
    app.loading = false;
    app.folderRename = null;
    app.activeVaultId = null;
  });

  it('asks before the vault opens, and Rename folder renames it and opens it', async () => {
    await openVault('vault-137');
    expect(app.folderRename).toEqual(check);
    expect(calls.some((c) => c.startsWith('invoke vault_open'))).toBe(false);
    calls.length = 0;
    await runFolderRename();
    expect(app.folderRename).toBeNull();
    expect(calls[0]).toBe('invoke vault_folder_rename loading=false');
    expect(calls).toContain('invoke vault_folder_check loading=true');
    expect(calls.at(-1)).toBe('invoke vault_open loading=true');
  });

  it('Cancel leaves the vault closed', async () => {
    await openVault('vault-137');
    cancelFolderRename();
    expect(app.folderRename).toBeNull();
    expect(app.activeVaultId).toBeNull();
  });

  it('keeps the dialog and looks for a move cut short when the rename fails', async () => {
    moveFails = true;
    pendingRecord = record;
    await openVault('vault-137');
    await expect(runFolderRename()).rejects.toThrow('disk full');
    expect(app.folderRename).toEqual(check);
    expect(app.pendingMove).toEqual(record);
    pendingRecord = null;
    app.pendingMove = null;
  });
});

describe('Rename in Vault info', () => {
  beforeEach(() => {
    calls.length = 0;
    moveFails = false;
    renameNeeded = false;
    app.activeVaultId = 'vault-137';
  });

  it('renames the vault and opens it again', async () => {
    const report = await renameVault('vault-137', 'Ideas');
    expect(report.name).toBe('Ideas');
    expect(calls[0]).toBe('invoke vault_rename loading=false');
    expect(calls.at(-1)).toBe('invoke vault_open loading=true');
  });

  it('opens the vault again and throws when the rename fails', async () => {
    moveFails = true;
    await expect(renameVault('vault-137', 'Ideas')).rejects.toThrow('disk full');
    expect(calls).toContain('invoke vault_move_pending loading=false');
    expect(calls.at(-1)).toBe('invoke vault_open loading=true');
  });
});

describe('Finish move for a move cut short', () => {
  beforeEach(() => {
    calls.length = 0;
    moveFails = false;
    renameNeeded = false;
    pendingRecord = record;
    app.loading = false;
    app.pendingMove = null;
    app.pendingMoveBusy = false;
    app.pendingMoveError = null;
  });

  it('finds the record, reruns the move and opens the vault again', async () => {
    await checkPendingMove();
    expect(app.pendingMove).toEqual(record);
    calls.length = 0;
    await finishPendingMove();
    expect(calls[0]).toBe('invoke vault_move loading=true');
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
