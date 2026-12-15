// The migration dialog (spec `vault-layout-migration`, design D6 of
// `flatten-vault-layout`): what the app tells the user before it moves a vault
// from the old `.cerbo/` layout to the flat one. The backend inspects the
// folder (`vault_migration_check`); this module turns that into the text the
// dialog shows, so it can be tested without a window.

/** `vault_migration_check`: an old-layout vault as the dialog sees it. */
export interface MigrationCheck {
  /** The vault root. */
  path: string;
  /** Root of a git repository the vault sits inside, below its top (one Cerbo does not own). */
  foreignRepo: string | null;
  /** Whether the vault root is itself the top of a git repository. */
  ownRepo: boolean;
  /** Root entries that are not vault files, sorted. */
  extraFiles: string[];
  /** What the flat layout puts at the vault root (folders end in `/`). */
  rootFiles: string[];
  /** An interrupted migration is waiting to be finished. */
  resuming: boolean;
  /**
   * Why the vault cannot be migrated at all: it was made by a Cerbo from
   * before 30 November 2026, whose page format nothing reads now. The dialog
   * then shows this and offers Cancel only.
   */
  tooOld: string | null;
}

/** The repository and commits of a migration with git (`cerbo migrate --git`). */
export interface GitMigration {
  branch: string;
  repositoryCreated: boolean;
  /** The commit of the old layout; null when none was needed. */
  safetyCommit: string | null;
  /** The commit of the migration; null when there was nothing to commit. */
  migrationCommit: string | null;
}

/** `vault_migrate`: what the dialog's Migrate did. */
export interface MigrationDone {
  objects: number;
  trash: number;
  guideWarnings: string[];
  /** Set when the migration ran with git. */
  git: GitMigration | null;
}

export type NoticeKind =
  "foreign-repo" | "extra-files" | "commit-first" | "move-advice";

export interface MigrationNotice {
  kind: NoticeKind;
  text: string;
}

/** How many extra file names the dialog lists before "and N more". */
export const EXTRA_FILES_SHOWN = 5;

/**
 * The vault shares its folder or repository with other things (a code
 * project, say). Cerbo then creates no repository and commits nothing, asks
 * the user to commit in their own repository first, and recommends moving
 * the vault into a folder of its own.
 */
export function isShared(check: MigrationCheck): boolean {
  return check.foreignRepo !== null || check.extraFiles.length > 0;
}

/**
 * The dialog offers "Create repository and migrate" (spec "Safety commit
 * before migration"): the vault is in a folder of its own, inside no
 * repository, and has no repository yet.
 */
export function canCreateRepository(check: MigrationCheck): boolean {
  return canMigrate(check) && !isShared(check) && !check.ownRepo;
}

/**
 * The dialog offers "Commit and migrate" next to Migrate: the vault folder is
 * its own repository and holds only vault files, so Cerbo can commit the old
 * state first and the migration after, as `cerbo migrate --git` does. Migrate
 * alone stays (design D6) for when git cannot commit; the old `.cerbo/` files
 * then stay at the repository's tip until `cerbo migrate --git` commits the
 * migration.
 */
export function commitsAroundMigrate(check: MigrationCheck): boolean {
  return canMigrate(check) && !isShared(check) && check.ownRepo;
}

/** The dialog offers Migrate at all: not for a vault too old to migrate. */
export function canMigrate(check: MigrationCheck): boolean {
  return check.tooOld === null;
}

/** Migrate stays disabled until the user confirms the warnings of a shared vault. */
export function needsConfirmation(check: MigrationCheck): boolean {
  return isShared(check);
}

/** `a, b, c and 2 more` for a list of names. */
export function listNames(names: string[], shown = EXTRA_FILES_SHOWN): string {
  const head = names.slice(0, shown).join(", ");
  const more = names.length - shown;
  return more > 0 ? `${head} and ${more} more` : head;
}

/** The sentence naming what the flat layout puts at the vault root. */
export function rootFilesSentence(check: MigrationCheck): string {
  return `Migration puts these at the vault root: ${check.rootFiles.join(", ")}. Your pages keep their ids and files.`;
}

/** The warnings for this vault, in the order the dialog shows them; none for a vault in a folder of its own. */
export function migrationNotices(check: MigrationCheck): MigrationNotice[] {
  const notices: MigrationNotice[] = [];
  if (check.foreignRepo !== null) {
    notices.push({
      kind: "foreign-repo",
      text: `This vault is inside the git repository at ${check.foreignRepo}, which Cerbo does not manage.`,
    });
  }
  if (check.extraFiles.length > 0) {
    notices.push({
      kind: "extra-files",
      text: `The vault folder also holds files that are not part of the vault: ${listNames(check.extraFiles)}.`,
    });
  }
  if (
    check.foreignRepo !== null ||
    (check.ownRepo && check.extraFiles.length > 0)
  ) {
    notices.push({
      kind: "commit-first",
      text: "Commit your work in that repository first: migration moves files and adds new ones at the vault root.",
    });
  }
  if (isShared(check)) {
    notices.push({
      kind: "move-advice",
      text: "We recommend moving the vault into a folder of its own, so that only vault files sit at its root.",
    });
  }
  return notices;
}
