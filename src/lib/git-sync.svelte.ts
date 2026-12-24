/**
 * Remote changes and sync conflicts of the desktop (change `add-vault-git`,
 * tasks 9.3 and 9.4). Listens for the daemon's `git-event`s, keeps one
 * remote-changes notice per vault, runs Sync, and holds the conflict list of
 * a stopped sync with its resolve and abort steps. After the last conflict
 * is resolved, the sync goes on by itself (merge commit and push).
 */

import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { app, closeAllDialogs, loadAttachments, loadPages, loadVaultObjects } from './stores.svelte';
import { gitState, refreshGitStatus } from './git.svelte';
import { changeCount, errorText } from './git-status';
import { AGENT_EVENT } from './agent/events';
import { changesNotDownloadedAttachment } from './object-refresh';
import { credentialArgs, sshArgs, withCredentials } from './git-auth';
import { askCredentials, askSsh } from './git-auth.svelte';
import { ensureGitIdentity } from './git-identity.svelte';
import type { VaultStats } from './vault-info';
import {
  GIT_EVENT,
  applyRemoteAhead,
  conflictsText,
  isGitEvent,
  isUncommittedError,
  remoteNotification,
  syncDoneText,
  type ConflictKind,
  type ConflictList,
  type GitDaemonEvent,
  type RemoteAheadEvent,
  type SyncReport,
} from './git-sync';

/** What the notice of one vault says after a sync step. */
export type SyncOutcome =
  | { kind: 'done'; text: string }
  | { kind: 'conflicts'; text: string }
  | { kind: 'uncommitted'; text: string }
  | { kind: 'error'; text: string };

export const syncState = $state({
  /** Remote changes not synced yet, by vault id. */
  remote: {} as Record<string, RemoteAheadEvent>,
  /** The vault a sync runs for, if one does. */
  running: null as string | null,
  /** The last sync step's outcome, shown in the notice, by vault id. */
  outcome: {} as Record<string, SyncOutcome>,
  /** The vault whose conflict list is open. */
  conflictsVault: null as string | null,
  /** The conflicts of the stopped sync of `conflictsVault` (null: none stopped). */
  conflicts: null as ConflictList | null,
  /** A resolve or abort runs. */
  busy: false,
  /** The last resolve or abort failure, shown in the conflict list. */
  error: null as string | null,
});

let unlisten: UnlistenFn | null = null;
let unlistenObjects: UnlistenFn | null = null;
let objectsReload: ReturnType<typeof setTimeout> | null = null;

/**
 * Read the object list and the attachment panel again soon: changes close
 * together (one sync downloading many attachments) share one reload.
 */
function reloadObjectsSoon(): void {
  objectsReload ??= setTimeout(() => {
    objectsReload = null;
    void loadVaultObjects();
    if (app.currentUuid) void loadAttachments(app.currentUuid);
  }, 150);
}

/** Start listening for git events; then let the daemon announce remote heads. Safe to call again. */
export async function initGitEvents(): Promise<void> {
  if (unlisten) return;
  unlisten = await listen<unknown>(GIT_EVENT, (e) => {
    if (isGitEvent(e.payload)) void onGitEvent(e.payload);
  });
  // A sync the desktop did not start (an agent's or the CLI's) may download
  // attachments shown as not downloaded; [`afterSync`] covers the desktop's own.
  unlistenObjects ??= await listen<unknown>(AGENT_EVENT, (e) => {
    if (changesNotDownloadedAttachment(e.payload, app.activeVaultId, app.vaultObjects)) reloadObjectsSoon();
  });
  try {
    await invoke('git_watch_remote_changes');
  } catch (e) {
    console.warn('git: cannot watch remote changes:', errorText(e));
  }
}

function vaultName(vaultId: string): string {
  return app.vaults.find((v) => v.id === vaultId)?.name ?? 'Cerbo';
}

async function onGitEvent(event: GitDaemonEvent): Promise<void> {
  if (event.kind === 'remote_ahead') {
    const { notices, isNew } = applyRemoteAhead(syncState.remote, event);
    if (!isNew) return;
    syncState.remote = notices;
    const { [event.vault]: _old, ...rest } = syncState.outcome;
    syncState.outcome = rest;
    void refreshGitStatus(app.activeVaultId);
    const { title, body } = remoteNotification(event, vaultName(event.vault));
    try {
      await invoke<boolean>('git_remote_notification', { vaultId: event.vault, title, body });
    } catch (e) {
      console.warn('git: no OS notification:', errorText(e));
    }
    return;
  }
  // A sync stopped on conflicts, run by an agent or the CLI: say so, and
  // refresh an open list.
  setOutcome(event.vault, { kind: 'conflicts', text: conflictsText(event.conflicts.length) });
  if (syncState.conflictsVault === event.vault) await loadConflicts(event.vault);
}

function setOutcome(vaultId: string, outcome: SyncOutcome | null): void {
  const { [vaultId]: _old, ...rest } = syncState.outcome;
  syncState.outcome = outcome ? { ...rest, [vaultId]: outcome } : rest;
}

/** Forget the remote changes of `vaultId`, and withdraw their OS notification. */
function forgetRemote(vaultId: string): void {
  const { [vaultId]: _gone, ...rest } = syncState.remote;
  syncState.remote = rest;
  invoke('git_clear_remote_notification', { vaultId }).catch((e) => {
    console.warn('git: cannot withdraw the OS notification:', errorText(e));
  });
}

/** Hide the notice of `vaultId` (Later). */
export function dismissNotice(vaultId: string): void {
  forgetRemote(vaultId);
  setOutcome(vaultId, null);
}

/**
 * Run `git_sync` for `vaultId`; a remote that wants a user name and token
 * opens the sign-in dialog and the sync runs again with them (spec
 * `vault-git-credentials`, "Asking for credentials").
 */
function syncWithCredentials(vaultId: string): Promise<SyncReport> {
  return withCredentials(
    (typed, ssh) => invoke<SyncReport>('git_sync', { vaultId, ...credentialArgs(typed), ...sshArgs(ssh) }),
    askCredentials('Sync', () => originUrl(vaultId)),
    askSsh('Sync'),
  );
}

/** The URL of the vault's `origin`, for the sign-in dialog; null when it has none. */
async function originUrl(vaultId: string): Promise<string | null> {
  const info = await invoke<VaultStats>('vault_info', { vaultId });
  return info.git?.remotes.find((r) => r.name === 'origin')?.url ?? null;
}

/**
 * Open the Commit & sync dialog for the open vault (change
 * `slim-window-toolbar`, design D3): sync needs the changes committed first,
 * and the dialog says so and does both.
 */
function openCommitAndSync(vaultId: string): void {
  dismissNotice(vaultId);
  closeAllDialogs();
  app.showCommitDialog = true;
}

/** Whether the open vault `vaultId` has uncommitted changes, as last read. */
function hasChanges(vaultId: string): boolean {
  return vaultId === app.activeVaultId && gitState.vaultId === vaultId && !!gitState.status && changeCount(gitState.status) > 0;
}

/**
 * Sync `vaultId`: fetch, merge, push. With uncommitted changes in the open
 * vault the Commit & sync dialog opens instead; another vault's refusal
 * shows in its notice. Conflicts open the conflict list.
 */
export async function runSync(vaultId: string): Promise<void> {
  if (syncState.running) return;
  if (hasChanges(vaultId)) {
    openCommitAndSync(vaultId);
    return;
  }
  // A merge commit needs an author.
  if (!(await ensureGitIdentity('sync'))) return;
  if (syncState.running) return;
  syncState.running = vaultId;
  setOutcome(vaultId, null);
  try {
    const report = await syncWithCredentials(vaultId);
    await afterSync(vaultId, report);
  } catch (e) {
    const text = errorText(e);
    if (isUncommittedError(text) && vaultId === app.activeVaultId) {
      // Changes came in after the status was read: the same dialog.
      openCommitAndSync(vaultId);
    } else {
      setOutcome(vaultId, isUncommittedError(text) ? { kind: 'uncommitted', text } : { kind: 'error', text });
    }
  } finally {
    syncState.running = null;
    void refreshGitStatus(app.activeVaultId);
  }
}

async function afterSync(vaultId: string, report: SyncReport): Promise<void> {
  if (vaultId === app.activeVaultId) {
    void loadPages();
    // Attachments the merge brought, or a retry downloaded, show (or stay
    // "not downloaded") in the page and the attachment panel.
    void loadVaultObjects();
    if (app.currentUuid) void loadAttachments(app.currentUuid);
  }
  forgetRemote(vaultId);
  if (report.status === 'conflicts') {
    setOutcome(vaultId, { kind: 'conflicts', text: conflictsText(report.conflicts.length) });
    await openConflicts(vaultId);
    return;
  }
  setOutcome(vaultId, { kind: 'done', text: syncDoneText(report) });
  if (syncState.conflictsVault === vaultId) syncState.conflicts = null;
}

/** Read the conflicts of a stopped sync of `vaultId` again. */
export async function loadConflicts(vaultId: string): Promise<ConflictList | null> {
  try {
    const list = await invoke<ConflictList | null>('git_conflicts', { vaultId });
    if (syncState.conflictsVault === vaultId) syncState.conflicts = list;
    return list;
  } catch (e) {
    if (syncState.conflictsVault === vaultId) syncState.error = errorText(e);
    return null;
  }
}

/** Open the conflict list of `vaultId`. */
export async function openConflicts(vaultId: string): Promise<void> {
  closeAllDialogs();
  syncState.conflictsVault = vaultId;
  syncState.conflicts = null;
  syncState.error = null;
  await loadConflicts(vaultId);
}

export function closeConflicts(): void {
  syncState.conflictsVault = null;
  syncState.conflicts = null;
  syncState.error = null;
}

/**
 * When the vault opens: a sync stopped earlier (also before a restart)
 * shows in its notice, with the conflict list one click away.
 */
export async function checkStoppedSync(vaultId: string | null): Promise<void> {
  if (!vaultId) return;
  try {
    const list = await invoke<ConflictList | null>('git_conflicts', { vaultId });
    if (list) setOutcome(vaultId, { kind: 'conflicts', text: conflictsText(list.conflicts.length) });
  } catch {
    // The daemon is away: nothing to show.
  }
}

/**
 * Resolve the open conflicts of `object`: `ours`, `theirs`, or the page's new
 * `content`. After the last one, the sync goes on: merge commit and push.
 */
export async function resolveConflict(
  vaultId: string,
  object: string,
  choice: { resolution: 'ours' | 'theirs' } | { content: string },
  kind?: ConflictKind,
): Promise<boolean> {
  if (syncState.busy) return false;
  syncState.busy = true;
  syncState.error = null;
  try {
    const remaining = await invoke<{ remaining: unknown[] }>('git_resolve', {
      vaultId,
      object,
      resolution: 'resolution' in choice ? choice.resolution : null,
      content: 'content' in choice ? choice.content : null,
      kind: kind ?? null,
    });
    if (vaultId === app.activeVaultId) void loadPages();
    if (remaining.remaining.length === 0) {
      await continueSync(vaultId);
    } else {
      await loadConflicts(vaultId);
    }
    return true;
  } catch (e) {
    syncState.error = errorText(e);
    await loadConflicts(vaultId);
    return false;
  } finally {
    syncState.busy = false;
    void refreshGitStatus(app.activeVaultId);
  }
}

/** Every conflict is resolved: make the merge commit and push (GitSync again). */
export async function continueSync(vaultId: string): Promise<void> {
  syncState.running = vaultId;
  try {
    const report = await syncWithCredentials(vaultId);
    await afterSync(vaultId, report);
    if (report.status === 'merged' && syncState.conflictsVault === vaultId) closeConflicts();
  } catch (e) {
    syncState.error = errorText(e);
    await loadConflicts(vaultId);
  } finally {
    syncState.running = null;
  }
}

/** Abort the stopped sync: the vault goes back to how it was before it. */
export async function abortSync(vaultId: string): Promise<boolean> {
  if (syncState.busy) return false;
  syncState.busy = true;
  syncState.error = null;
  try {
    await invoke('git_abort', { vaultId });
    setOutcome(vaultId, { kind: 'done', text: 'Sync aborted: the vault is as it was before.' });
    if (vaultId === app.activeVaultId) void loadPages();
    closeConflicts();
    return true;
  } catch (e) {
    syncState.error = errorText(e);
    return false;
  } finally {
    syncState.busy = false;
    void refreshGitStatus(app.activeVaultId);
  }
}
