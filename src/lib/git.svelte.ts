/**
 * The open vault's git status, shared by the toolbar indicator, the Commit
 * dialog and the `git.commit` action (change `add-vault-git`, task 9.1).
 * `status` is null for a vault that is not git-backed, so nothing git shows.
 */

import { invoke } from '@tauri-apps/api/core';
import type { GitStatus } from './git-status';
import { errorText } from './git-status';

export const gitState = $state({
  /** The vault `status` belongs to. */
  vaultId: null as string | null,
  status: null as GitStatus | null,
  /** Why the last refresh failed (the daemon is away, …); the old status stays. */
  error: null as string | null,
});

let pending: Promise<void> | null = null;
let again = false;

/**
 * Read the status of `vaultId` again. Calls that come while one runs are
 * folded into one more run after it, so a burst of saves costs two reads.
 */
export function refreshGitStatus(vaultId: string | null): Promise<void> {
  if (vaultId !== gitState.vaultId) {
    gitState.vaultId = vaultId;
    gitState.status = null;
    gitState.error = null;
  }
  if (!vaultId) return Promise.resolve();
  if (pending) {
    again = true;
    return pending;
  }
  pending = (async () => {
    do {
      again = false;
      const id = gitState.vaultId;
      if (!id) break;
      try {
        const status = await invoke<GitStatus | null>('git_status', { vaultId: id });
        if (gitState.vaultId === id) {
          gitState.status = status;
          gitState.error = null;
        }
      } catch (e) {
        if (gitState.vaultId === id) gitState.error = errorText(e);
      }
    } while (again);
  })().finally(() => {
    pending = null;
  });
  return pending;
}
