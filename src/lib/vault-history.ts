/**
 * The vault history and the trash (change `add-vault-history`; specs
 * `vault-history-view` and `trash-view`): what their rows say and which
 * buttons they get.
 *
 * Pure helpers, free of Tauri and Svelte, so they run under vitest.
 */
import type { GitObjectStatus } from './git-status';
import { isDiffable, typeLabel } from './object-types';

/** The object type of a kind as the daemon's git calls name it (`page` is a note). */
export function kindType(kind: string | undefined): string {
  if (!kind || kind === 'page') return 'Note';
  return kind.charAt(0).toUpperCase() + kind.slice(1);
}

/** The name people see for a kind: "Note", "Database". */
export function kindLabel(kind: string | undefined): string {
  return typeLabel(kindType(kind));
}

const has = (object: { changes?: string[] }, change: string) => (object.changes ?? []).includes(change);

/** "edited, renamed"; "changed" when the status names nothing. */
export function changesText(object: { changes?: string[] }): string {
  const changes = object.changes ?? [];
  return changes.length > 0 ? changes.join(', ') : 'changed';
}

/**
 * Whether an uncommitted object gets View diff: its type diffs and its text
 * differs from the last commit (created or edited, and not gone for good).
 */
export function canViewDiff(object: GitObjectStatus): boolean {
  if (!isDiffable(kindType(object.kind))) return false;
  if (has(object, 'deleted')) return false;
  return has(object, 'created') || has(object, 'edited');
}

/** Whether a commit's object gets Preview: its type diffs and the commit changed its text. */
export function canPreview(object: GitObjectStatus): boolean {
  if (!isDiffable(kindType(object.kind))) return false;
  return has(object, 'created') || has(object, 'edited');
}

/**
 * Whether an uncommitted object gets Discard changes: all but one created
 * since the last commit that already lies in the trash (there is nothing to
 * put back).
 */
export function canDiscard(object: GitObjectStatus): boolean {
  return !(has(object, 'created') && has(object, 'trashed'));
}

/** What Discard changes will do to `object`, for its confirmation. */
export function discardPlan(object: GitObjectStatus): { text: string; button: string } {
  const what = kindLabel(object.kind).toLowerCase() || 'object';
  if (has(object, 'created')) {
    return {
      text: `This ${what} was created after the last commit. It will be moved to the trash, where it can be restored.`,
      button: 'Move to trash',
    };
  }
  if (has(object, 'trashed') || has(object, 'deleted')) {
    return {
      text: `This ${what} will come back as the last commit has it. Changes made to it since then will be lost. This cannot be undone.`,
      button: 'Bring back',
    };
  }
  if (has(object, 'restored')) {
    return {
      text: `The last commit has this ${what} in the trash. It will be moved back there, and changes made to it since then will be lost. This cannot be undone.`,
      button: 'Discard changes',
    };
  }
  return {
    text: `The ${what} will go back to the last commit. Its uncommitted changes will be lost. This cannot be undone.`,
    button: 'Discard changes',
  };
}

/** One entry of the vault trash, as `trash_list` answers. */
export interface TrashEntry {
  uuid: string;
  kind?: string;
  title: string;
  /** `YYYYMMDDTHHMMSS.ffffffZ`, from the entry's name. */
  deleted: string;
  /** The entry's folder name; unique in the trash. */
  entry?: string;
}

/** A row's key: the entry's name, else what an older list gives. */
export function trashKey(entry: TrashEntry): string {
  return entry.entry ?? `${entry.deleted}-${entry.uuid}`;
}

/** "Trash is empty", "Trash: 1 object", "Trash: 137 objects". */
export function trashCountText(count: number): string {
  if (count === 0) return 'Trash is empty';
  return count === 1 ? 'Trash: 1 object' : `Trash: ${count} objects`;
}

/** When an entry was deleted, in Unix seconds; null when the stamp does not read. */
export function deletedTime(stamp: string): number | null {
  const m = /^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})(?:\.\d+)?Z$/.exec(stamp);
  if (!m) return null;
  const [y, mo, d, h, mi, s] = m.slice(1).map(Number);
  return Math.floor(Date.UTC(y, mo - 1, d, h, mi, s) / 1000);
}

/**
 * The keys of the entries that offer Restore: the newest of each object (the
 * list is newest first), since restoring brings that one back.
 */
export function restorable(entries: TrashEntry[]): Set<string> {
  const seen = new Set<string>();
  const out = new Set<string>();
  for (const entry of entries) {
    if (seen.has(entry.uuid)) continue;
    seen.add(entry.uuid);
    out.add(trashKey(entry));
  }
  return out;
}

/** What Empty trash will do, for its confirmation. */
export function emptyTrashText(count: number, gitBacked: boolean): string {
  const objects = count === 1 ? '1 object' : `${count} objects`;
  const base = `${objects} will be removed from the trash for good. This cannot be undone from Cerbo.`;
  return gitBacked ? `${base} Versions already committed stay in the vault's history.` : base;
}

/** How many commits the history asks for at once, and at most. */
export const HISTORY_PAGE = 50;
export const HISTORY_MAX = 1000;

/** The next limit for "Show more". */
export function nextLimit(limit: number): number {
  return Math.min(HISTORY_MAX, limit + HISTORY_PAGE);
}

/** Whether older commits may exist: the list is as long as was asked for. */
export function mayHaveMore(shown: number, limit: number): boolean {
  return shown >= limit && limit < HISTORY_MAX;
}
