/**
 * The open vault's trash, shared by the toolbar's Trash button and the trash
 * view (change `add-vault-history`, spec `trash-view`): its entries, newest
 * first, in every vault, git-backed or not.
 */
import { invoke } from '@tauri-apps/api/core';
import type { TrashEntry } from './vault-history';

export const trashState = $state({
  /** The vault `entries` belong to. */
  vaultId: null as string | null,
  entries: [] as TrashEntry[],
  /** Why the last read failed; the old entries stay. */
  error: null as string | null,
});

let pending: Promise<void> | null = null;
let again = false;

/**
 * Read the trash of `vaultId` again. Calls that come while one runs are
 * folded into one more run after it.
 */
export function refreshTrash(vaultId: string | null): Promise<void> {
  if (vaultId !== trashState.vaultId) {
    trashState.vaultId = vaultId;
    trashState.entries = [];
    trashState.error = null;
  }
  if (!vaultId) return Promise.resolve();
  if (pending) {
    again = true;
    return pending;
  }
  pending = (async () => {
    do {
      again = false;
      const id = trashState.vaultId;
      if (!id) break;
      try {
        const entries = await invoke<TrashEntry[]>('trash_list');
        if (trashState.vaultId === id) {
          trashState.entries = entries;
          trashState.error = null;
        }
      } catch (e) {
        if (trashState.vaultId === id) trashState.error = String(e);
      }
    } while (again);
  })().finally(() => {
    pending = null;
  });
  return pending;
}
