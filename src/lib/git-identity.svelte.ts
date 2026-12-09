/**
 * The commit identity: the name and email commits are made with. Without git
 * config (as on a phone) commits would fail with "no commit identity is set",
 * so the app asks for one first ({@link ensureGitIdentity}) and saves it as
 * Cerbo's own identity in `git.toml`. "Git name and email" in the menu
 * changes it.
 */

import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { app } from './stores.svelte';

type Invoke = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;

export interface GitIdentity {
  name: string;
  email: string;
}

export const identityState = $state({
  /** What the identity is needed for ("commit", "sync"); '' when opened from the menu. */
  action: '',
});

let pending: ((saved: boolean) => void) | null = null;

/**
 * Resolve true when commits have an identity, asking for one when none is
 * set; false when the person cancels. When the identity cannot be looked up
 * the operation goes ahead and reports its own error.
 */
export async function ensureGitIdentity(action: string, invoke: Invoke = tauriInvoke): Promise<boolean> {
  try {
    if (await invoke<GitIdentity | null>('git_identity')) return true;
  } catch {
    return true;
  }
  pending?.(false);
  identityState.action = action;
  app.showGitIdentity = true;
  return new Promise((resolve) => {
    pending = resolve;
  });
}

/** The dialog closed: saved, or cancelled. Answers a waiting {@link ensureGitIdentity}. */
export function answerIdentity(saved: boolean): void {
  const resolve = pending;
  pending = null;
  app.showGitIdentity = false;
  identityState.action = '';
  resolve?.(saved);
}
