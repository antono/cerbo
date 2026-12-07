/**
 * Remote changes and sync conflicts (change `add-vault-git`, tasks 9.3 and
 * 9.4; spec `vault-git` "Notify about remote changes", "Manual sync",
 * "Conflicts stop sync"). The daemon events the desktop forwards as the
 * Tauri event `git-event`, the answers of `git_sync`, `git_resolve` and
 * `git_conflicts`, and the words the window shows for them.
 *
 * Pure helpers, free of Tauri and Svelte, so they run under vitest.
 */

/** Tauri event carrying a daemon git event (`src-tauri/src/agent.rs`). */
export const GIT_EVENT = 'git-event';

/** A background fetch found commits the local branch lacks. */
export interface RemoteAheadEvent {
  kind: 'remote_ahead';
  vault: string;
  branch: string;
  /** The remote head announced; one notification per head. */
  head: string;
  count: number;
  /** Newest first, at most 20. */
  subjects: string[];
}

export type ConflictKind = 'text' | 'title' | 'property' | 'deleted';

/** A sync stopped on conflicts, whoever ran it (an agent, the CLI). */
export interface SyncConflictEvent {
  kind: 'sync_conflict';
  vault: string;
  branch: string;
  remote_commits: number;
  conflicts: { object: string; title: string; kind: ConflictKind }[];
}

export type GitDaemonEvent = RemoteAheadEvent | SyncConflictEvent;

/** One file of a conflict: its text in the merge base, here and on the remote. */
export interface ConflictFileTexts {
  path: string;
  base: string | null;
  local: string | null;
  remote: string | null;
  attachment?: boolean;
  binary?: boolean;
}

/** One open conflict, as `git_conflicts` lists it. */
export interface Conflict {
  /** The object's uuid, or the path of a vault file outside the objects. */
  object: string;
  title: string;
  kind: ConflictKind;
  /** For a deleted conflict: the side that trashed or deleted the object. */
  deleted_on?: 'local' | 'remote';
  /** For a title or property conflict: the properties both sides changed. */
  properties?: string[];
  /** For a text conflict: the page in the merge base, here and on the remote. */
  base?: string | null;
  local?: string | null;
  remote?: string | null;
  /** For a text conflict: the page as it is now, with conflict markers. */
  merged?: string | null;
  files: ConflictFileTexts[];
}

/** A sync stopped on conflicts (`git_conflicts`; null when none is). */
export interface ConflictList {
  branch: string;
  remote_commits: number;
  /** A step failed half-way: only abort is possible. */
  interrupted: boolean;
  /** The conflicts still open; empty once every one is resolved. */
  conflicts: Conflict[];
}

/** What `git_sync` answers. */
export type SyncReport =
  | {
      status: 'merged';
      outcome: 'up_to_date' | 'fast_forward' | 'merged';
      remote_commits: number;
      needs_push: boolean;
      pushed?: unknown;
      not_downloaded?: string[];
    }
  | { status: 'conflicts'; remote_commits: number; conflicts: { object: string; title: string; kind: ConflictKind }[] };

export function isGitEvent(payload: unknown): payload is GitDaemonEvent {
  if (!payload || typeof payload !== 'object') return false;
  const kind = (payload as { kind?: unknown }).kind;
  return kind === 'remote_ahead' || kind === 'sync_conflict';
}

/** "1 new commit", "3 new commits". */
export function newCommitsText(count: number): string {
  return count === 1 ? '1 new commit' : `${count} new commits`;
}

/** How many subjects the in-app notification lists before "and N more". */
export const SHOWN_SUBJECTS = 5;

/** The subjects to list and how many more there are. */
export function shownSubjects(event: Pick<RemoteAheadEvent, 'count' | 'subjects'>, limit = SHOWN_SUBJECTS): { subjects: string[]; more: number } {
  const subjects = event.subjects.slice(0, limit);
  return { subjects, more: Math.max(0, event.count - subjects.length) };
}

/**
 * The OS notification of new remote commits: the vault and the count as the
 * title, the subjects as the body (spec scenario "New commits upstream").
 */
export function remoteNotification(event: RemoteAheadEvent, vaultName: string): { title: string; body: string } {
  const { subjects, more } = shownSubjects(event, 3);
  const lines = subjects.map((s) => `• ${s}`);
  if (more > 0) lines.push(`and ${more} more`);
  lines.push('Open Cerbo to sync.');
  return { title: `${vaultName}: ${newCommitsText(event.count)} on ${event.branch}`, body: lines.join('\n') };
}

/**
 * The remote notices to keep after `event`: one per vault, replaced by a
 * newer head; the same head again changes nothing (spec scenario "Same remote
 * head again").
 */
export function applyRemoteAhead(notices: Record<string, RemoteAheadEvent>, event: RemoteAheadEvent): { notices: Record<string, RemoteAheadEvent>; isNew: boolean } {
  const held = notices[event.vault];
  if (held && held.head === event.head) return { notices, isNew: false };
  return { notices: { ...notices, [event.vault]: event }, isNew: true };
}

/** The kind of a conflict, as the list names it (spec: text, title, other property, deleted on one side). */
export function conflictKindLabel(conflict: Pick<Conflict, 'kind' | 'deleted_on'>): string {
  switch (conflict.kind) {
    case 'text':
      return 'Text conflict';
    case 'title':
      return 'Title conflict';
    case 'property':
      return 'Other property conflict';
    case 'deleted':
      if (conflict.deleted_on === 'local') return 'Deleted here, edited on the remote';
      if (conflict.deleted_on === 'remote') return 'Deleted on the remote, edited here';
      return 'Deleted on one side';
  }
}

/**
 * The words of the take-ours and take-theirs buttons. For a deleted
 * conflict they say what happens to the page (spec scenario "Trashed on one
 * side, edited on the other": keep the edited page or trash it).
 */
export function resolutionLabels(conflict: Pick<Conflict, 'kind' | 'deleted_on'>): { ours: string; theirs: string } {
  if (conflict.kind === 'deleted') {
    if (conflict.deleted_on === 'remote') return { ours: 'Keep the edited page', theirs: 'Trash it' };
    if (conflict.deleted_on === 'local') return { ours: 'Trash it', theirs: 'Keep the edited page' };
  }
  return { ours: 'Take mine', theirs: 'Take theirs' };
}

/** Whether a conflict can be edited by hand: a text conflict with both texts. */
export function canEdit(conflict: Conflict): boolean {
  return conflict.kind === 'text' && typeof conflict.local === 'string' && typeof conflict.remote === 'string';
}

/** What the Edit field starts with: the page with conflict markers, else this machine's text. */
export function editStart(conflict: Conflict): string {
  return conflict.merged ?? conflict.local ?? '';
}

/**
 * Whether `text` still holds git conflict markers. A lone `=======` line is a
 * Markdown setext heading underline, so it counts only as the separator of a
 * hunk: what marks a leftover conflict is a `<<<<<<<` or `>>>>>>>` line.
 */
export function hasConflictMarkers(text: string): boolean {
  return /^(<{7}|>{7})( |$)/m.test(text);
}

/**
 * What to ask the agent for one conflict. The agent reads the texts itself
 * with `git_sync` and resolves with `git_resolve`. The object (a uuid, or the
 * path of a vault file that may come from the remote) and the title are data,
 * so both are JSON-quoted.
 */
export function agentResolvePrompt(conflict: Pick<Conflict, 'object' | 'title' | 'kind'>): string {
  const kind = conflict.kind === 'deleted' ? 'deleted-on-one-side' : conflict.kind;
  return [
    `A sync of this vault stopped on conflicts. Please resolve the ${kind} conflict of the object ${JSON.stringify(conflict.object)}`,
    `(titled ${JSON.stringify(conflict.title)}).`,
    'Call git_sync to read the open conflicts with their base, local and remote texts, then resolve this one with',
    'git_resolve: `ours`, `theirs`, or for a text conflict the merged page text that keeps both sides\' changes.',
    'Resolve only this conflict.',
  ].join(' ');
}

/** "Synced: …" after a sync that merged. */
export function syncDoneText(report: Extract<SyncReport, { status: 'merged' }>): string {
  const pushed = report.pushed ? ' and pushed' : '';
  let text: string;
  switch (report.outcome) {
    case 'up_to_date':
      text = report.pushed ? 'Synced: local commits pushed.' : 'Already up to date.';
      break;
    case 'fast_forward':
      text = `Synced: ${newCommitsText(report.remote_commits)} pulled${pushed}.`;
      break;
    case 'merged':
      text = `Synced: ${newCommitsText(report.remote_commits)} merged${pushed}.`;
      break;
  }
  // Spec `vault-git-lfs` "Missing attachment content": the next sync retries.
  const missing = report.not_downloaded?.length ?? 0;
  if (missing > 0) {
    text += missing === 1
      ? ' 1 attachment is not downloaded yet; the next sync tries again.'
      : ` ${missing} attachments are not downloaded yet; the next sync tries again.`;
  }
  return text;
}

/** Whether a failed sync was refused for uncommitted changes, so the window offers to commit first. */
export function isUncommittedError(message: string): boolean {
  return /uncommitted/i.test(message);
}

/** "Sync stopped on 2 conflicts". */
export function conflictsText(count: number): string {
  return count === 1 ? 'Sync stopped on 1 conflict' : `Sync stopped on ${count} conflicts`;
}
