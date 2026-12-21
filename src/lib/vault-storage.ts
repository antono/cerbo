/**
 * Cerbo's vault storage and vault folder names in the desktop app (specs
 * `vault-storage` and `vault-folder-name`): the New vault form, the required
 * rename of a folder without `.cerbo`, and a move cut short, as plain
 * functions the components and the store share, so they can be tested
 * without a window.
 */

/** The suffix of every vault folder (spec `vault-folder-name`). */
export const VAULT_SUFFIX = '.cerbo';

/**
 * The slug of a vault name, as `cerbo_core::vault_folder::slug` makes it:
 * lowercase, every run of characters that are not letters or digits (of any
 * script) becomes one `-`, none at either end. `null` when nothing is left.
 */
export function vaultSlug(name: string): string | null {
  const slug = name
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter((part) => part !== '')
    .join('-');
  return slug || null;
}

/** `<slug>.cerbo`, or `null` for a name without letters or digits. */
export function vaultFolderName(name: string): string | null {
  const slug = vaultSlug(name);
  return slug ? slug + VAULT_SUFFIX : null;
}

/** Whether the last segment of `path` is `<something>.cerbo`. */
export function hasVaultSuffix(path: string): boolean {
  const last = path.trim().replace(/[/\\]+$/, '').split(/[/\\]/).pop() ?? '';
  return last.length > VAULT_SUFFIX.length && last.endsWith(VAULT_SUFFIX);
}

/**
 * `vault_folder_check`: a registered vault whose folder lacks `.cerbo`, the
 * folder now and the one "Rename folder" moves it to.
 */
export interface FolderRename {
  id: string;
  from: string;
  to: string;
}

/** `vault_rename`: what the rename did. */
export interface RenameReport {
  id: string;
  name: string;
  previousName: string;
  from: string;
  to: string;
}

/** `vault_move`: what the move did. */
export interface MoveReport {
  id: string;
  from: string;
  to: string;
  method: 'rename' | 'copy';
  resumed: boolean;
  active: boolean;
}

/**
 * `vault_move_pending`: a move cut short (`move.toml`). Until it is finished
 * the registry may still name the old, now missing folder; "Finish move"
 * reruns the move, which finishes it.
 */
export interface PendingMove {
  id: string;
  from: string;
  to: string;
  state: 'renaming' | 'copying' | 'copied' | 'placed' | 'registered';
}

/** Why the New vault form cannot be sent yet, or `null`. The folder is optional. */
export function newVaultProblem(name: string, path = ''): string | null {
  if (!name.trim()) return 'Enter a name for the vault.';
  if (!vaultSlug(name)) return 'The name needs a letter or a digit.';
  if (path.trim() && !hasVaultSuffix(path)) return `The folder name must end in ${VAULT_SUFFIX}.`;
  return null;
}

/** What `vault_create` gets: a trimmed name, and `null` for "into storage". */
export function createVaultArgs(name: string, path: string): { name: string; path: string | null } {
  return { name: name.trim(), path: path.trim() || null };
}
