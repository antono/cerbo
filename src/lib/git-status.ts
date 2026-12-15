/**
 * The git status indicator (change `add-vault-git`, task 9.1; spec
 * `vault-git` "Background fetch", scenario "Offline"): how many objects and
 * files have uncommitted changes, how the branch stands against `origin` as
 * last fetched, and when that fetch was. Shown only for git-backed vaults:
 * `git_status` answers `null` for any other vault.
 *
 * Pure helpers, free of Tauri and Svelte, so they run under vitest.
 */

/** A changed object, as cerboid's `git_status` lists it. */
export interface GitObjectStatus {
  uuid: string;
  kind?: string;
  title?: string;
  changes?: string[];
}

/** What `git_status` answers for a git-backed vault. */
export interface GitStatus {
  /** The vault branch; null on a detached HEAD. */
  branch: string | null;
  /** Nothing to commit (files that are not vault data do not count). */
  clean: boolean;
  objects: GitObjectStatus[];
  files: unknown[];
  other_files?: unknown[];
  has_remote: boolean;
  /** Commits `origin/<branch>` lacks; null when there is no remote branch. */
  ahead: number | null;
  /** Commits on `origin/<branch>` the branch lacks. */
  behind: number | null;
  /** RFC 3339 time of the last successful fetch, or null. */
  last_fetch: string | null;
}

/** Uncommitted changes: one per changed object or vault file. */
export function changeCount(status: GitStatus): number {
  return status.objects.length + status.files.length;
}

/** "1 change", "137 changes", "No changes". */
export function changesText(count: number): string {
  if (count === 0) return 'No changes';
  return count === 1 ? '1 change' : `${count} changes`;
}

/**
 * When the last fetch was, in words: "just now", "5 min ago", "3 h ago",
 * "2 days ago"; "never" without one. `now` in milliseconds.
 */
export function fetchedAgo(lastFetch: string | null, now: number): string {
  if (!lastFetch) return 'never';
  const at = Date.parse(lastFetch);
  if (Number.isNaN(at)) return 'never';
  const seconds = Math.max(0, Math.round((now - at) / 1000));
  if (seconds < 60) return 'just now';
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} h ago`;
  const days = Math.floor(hours / 24);
  return days === 1 ? '1 day ago' : `${days} days ago`;
}

/** What the indicator shows in the toolbar. */
export interface IndicatorView {
  /** Uncommitted changes. */
  count: number;
  /** `↑2`, or null when nothing is ahead (or there is no remote branch). */
  ahead: string | null;
  /** `↓3`, or null when nothing is behind. */
  behind: string | null;
  /** "fetched 5 min ago"; null without a remote. */
  fetched: string | null;
  /** The tooltip and accessible name: every part in words. */
  title: string;
}

export function indicatorView(status: GitStatus, now: number): IndicatorView {
  const count = changeCount(status);
  const ahead = status.ahead ? `↑${status.ahead}` : null;
  const behind = status.behind ? `↓${status.behind}` : null;
  const fetched = status.has_remote ? `fetched ${fetchedAgo(status.last_fetch, now)}` : null;
  const parts = [`Git: ${changesText(count).toLowerCase()} to commit`];
  if (status.branch) parts.push(`on ${status.branch}`);
  if (status.has_remote) {
    if (status.ahead === null && status.behind === null) {
      parts.push('not on the remote yet');
    } else {
      if (status.ahead) parts.push(`${status.ahead} to push`);
      if (status.behind) parts.push(`${status.behind} to pull`);
      if (!status.ahead && !status.behind) parts.push('up to date with the remote');
    }
    parts.push(`last fetch ${fetchedAgo(status.last_fetch, now)}`);
  } else {
    parts.push('no remote');
  }
  return { count, ahead, behind, fetched, title: parts.join(', ') };
}

/** What the toolbar's Sync button shows. */
export interface SyncButtonView {
  /** Commits to push or to pull, or the branch is not on the remote yet. */
  pending: boolean;
  /** The tooltip and accessible name. */
  title: string;
}

/**
 * The Sync button of a vault with a remote; null without one (nothing to
 * sync with).
 */
export function syncButtonView(status: GitStatus): SyncButtonView | null {
  if (!status.has_remote) return null;
  const parts: string[] = [];
  if (status.ahead === null && status.behind === null) {
    parts.push('branch not on the remote yet');
  } else {
    if (status.ahead) parts.push(`${status.ahead} to push`);
    if (status.behind) parts.push(`${status.behind} to pull`);
  }
  const pending = parts.length > 0;
  const title = `Sync with remote: pull and push${pending ? ` (${parts.join(', ')})` : ''}`;
  return { pending, title };
}

/** The text of a failed Tauri command: its `message`, or the value itself. */
export function errorText(e: unknown): string {
  if (e && typeof e === 'object' && 'message' in e && typeof (e as { message: unknown }).message === 'string') {
    return (e as { message: string }).message;
  }
  return String(e);
}
