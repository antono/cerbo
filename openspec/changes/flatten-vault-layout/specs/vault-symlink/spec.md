# Spec Delta

## MODIFIED Requirements

### Requirement: Repository discovery for `cerbo symlink`

The system SHALL discover the cerbo vault by walking up from the current working directory looking for a directory containing a `cerbo.toml` file. The first such directory found is the vault root. If no `cerbo.toml` is found before reaching the filesystem root or a mount-point boundary, the command SHALL abort with the message `not a cerbo vault (or any parent up to mount point)` written to stderr and exit non-zero. The command SHALL NOT accept a positional argument for vault selection.

#### Scenario: Run from vault root
- **WHEN** user runs `cerbo symlink` in a directory containing `cerbo.toml`
- **THEN** that directory is treated as the vault root
- **THEN** the command proceeds against it

#### Scenario: Run from nested subdirectory
- **WHEN** user runs `cerbo symlink` from `<vault-root>/notes/rust/`
- **THEN** the command walks up, finds `cerbo.toml` at `<vault-root>/`
- **THEN** the command proceeds with `<vault-root>/` as the root

#### Scenario: Run outside any cerbo vault
- **WHEN** user runs `cerbo symlink` from a directory with no `cerbo.toml` in any ancestor
- **THEN** the command exits non-zero
- **THEN** stderr contains `not a cerbo vault (or any parent up to mount point)`

#### Scenario: Mount-point boundary
- **WHEN** the walk-up would cross a filesystem mount-point boundary before finding `cerbo.toml`
- **THEN** the command stops at the boundary
- **THEN** exits as if no repository was found

#### Scenario: Reject positional argument
- **WHEN** user runs `cerbo symlink some-name`
- **THEN** the command exits non-zero with a clap usage error

### Requirement: Fixed output location at `<vault-root>/cerbo/`

The system SHALL materialise the symlink tree at the fixed path `<vault-root>/cerbo/`. The output directory name SHALL be the literal string `cerbo`, independent of the repository's basename. The tree SHALL always live inside the repository (the same directory tree that contains `cerbo.toml`).

#### Scenario: Output directory path
- **WHEN** `cerbo symlink` succeeds in a repository at `/home/anton/my-notes/`
- **THEN** the tree is at `/home/anton/my-notes/cerbo/`

#### Scenario: Output name is independent of repository basename
- **WHEN** `cerbo symlink` succeeds in a repository at `/srv/data/`
- **THEN** the tree is at `/srv/data/cerbo/`, not `/srv/data/data/`

### Requirement: Symlink target form

The system SHALL set each leaf symlink's target to the page file `<vault-root>/vault/<uuid>/page.md` (NOT to the object directory). The target SHALL be expressed as a relative path computed from the symlink's parent directory.

#### Scenario: Relative target from root leaf
- **WHEN** a symlink is created at `<vault-root>/cerbo/home.md` for object `<uuid>`
- **THEN** its `readlink` value is `../vault/<uuid>/page.md`

#### Scenario: Relative target from nested leaf
- **WHEN** a symlink is created at `<vault-root>/cerbo/notes/rust/ownership.md` for object `<uuid>`
- **THEN** its `readlink` value is `../../../vault/<uuid>/page.md`

#### Scenario: Target is page.md, not the object directory
- **WHEN** any leaf symlink is created
- **THEN** its target SHALL end with `/vault/<uuid>/page.md`
- **THEN** its target SHALL NOT point to the object directory itself

#### Scenario: Repository is portable
- **WHEN** the repository directory is moved (e.g. `mv my-notes /backup/my-notes`)
- **THEN** every leaf symlink continues to resolve correctly without rebuild

### Requirement: Full rebuild semantics

The system SHALL rebuild the entire symlink tree on every run. There SHALL be no partial or incremental mode. `vault/` is the single source of truth — anything previously materialised that no longer matches the current metadata SHALL be removed.

#### Scenario: Stale slug is removed on rebuild
- **WHEN** a page previously had `cerbo:slug "old-name"` and now has `cerbo:slug "new-name"`
- **AND** `cerbo symlink` is run
- **THEN** no symlink named `old-name` exists under `<vault-root>/cerbo/`
- **THEN** a symlink named `new-name` exists at the corresponding location

#### Scenario: Deleted page leaves no orphan symlink
- **WHEN** an object directory is removed from `vault/`
- **AND** `cerbo symlink` is run
- **THEN** no symlink in `<vault-root>/cerbo/` points to the removed UUID

### Requirement: Safe-wipe rule

Before removing or replacing `<vault-root>/cerbo/`, the system SHALL walk it recursively and verify EVERY entry is either a directory containing only safe entries OR a symlink whose canonicalised target lives under `<vault-root>/vault/`. If any other entry is found (regular file, symlink to elsewhere, device node, etc.), the system SHALL abort with an error listing offending paths and SHALL leave the existing tree untouched.

#### Scenario: All entries are this repository's symlinks
- **WHEN** every leaf under `<vault-root>/cerbo/` is a symlink resolving inside `<vault-root>/vault/`
- **THEN** the safe-wipe check passes
- **THEN** the rebuild proceeds

#### Scenario: Regular file in the tree
- **WHEN** any path under `<vault-root>/cerbo/` is a regular file (not a directory or symlink)
- **THEN** the command exits non-zero
- **THEN** stderr lists that path
- **THEN** `<vault-root>/cerbo/` is unmodified

#### Scenario: Symlink to foreign target
- **WHEN** a symlink under `<vault-root>/cerbo/` points outside `<vault-root>/vault/`
- **THEN** the command exits non-zero
- **THEN** stderr lists that symlink and its target
- **THEN** `<vault-root>/cerbo/` is unmodified

#### Scenario: Symlink to another repository's objects
- **WHEN** a symlink under `<vault-root>/cerbo/` points into a DIFFERENT cerbo vault's `vault/`
- **THEN** the command exits non-zero (the safe-wipe check is scoped to this repository's `vault/` only)
- **THEN** `<vault-root>/cerbo/` is unmodified
