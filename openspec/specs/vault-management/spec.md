# Vault Management

## Purpose
Manage vault initialization and registration using `cerbo init` command.
## Requirements

### Requirement: Initialize vault
The system SHALL provide `cerbo init` command that initializes a new vault in the current
directory. The command SHALL create `.cerbo/` directory with `objects/` and
`ontology-map.toml`. The command SHALL create bundled ontology objects (Schema.org, FOAF).
The command SHALL ensure that the vault root contains a `.gitignore` file with a line of
exactly `/cerbo/`, so the materialised symlink tree (see the `vault-symlink` capability) is
never committed, and a line of exactly `/.cerbo/trash/`, so deleted objects are not
committed.

#### Scenario: Initialize new vault
- **WHEN** user runs `cerbo init` in an empty directory
- **THEN** `.cerbo/` directory is created
- **THEN** `.cerbo/objects/` directory is created
- **THEN** `.cerbo/ontology-map.toml` is created
- **THEN** Schema.org ontology object is created in `.cerbo/objects/<uuid>/`
- **THEN** FOAF ontology object is created in `.cerbo/objects/<uuid>/`
- **THEN** `.gitignore` is created at the vault root containing the line `/cerbo/`
- **THEN** `.gitignore` contains the line `/.cerbo/trash/`
- **THEN** no `.cerbo/index.json` is created

#### Scenario: Re-run init on existing vault
- **WHEN** user runs `cerbo init` on a directory with existing `.cerbo/`
- **THEN** the command SHALL succeed without error
- **THEN** existing objects SHALL NOT be deleted
- **THEN** existing `ontology-map.toml` SHALL NOT be overwritten

#### Scenario: Append `/cerbo/` to existing `.gitignore`
- **WHEN** user runs `cerbo init` in a directory where `.gitignore` exists and does NOT already contain a line exactly matching `/cerbo/`
- **THEN** the command appends a section to `.gitignore` containing a one-line comment (e.g. `# Cerbo symlink tree (regenerate with: cerbo symlink)`) followed by the line `/cerbo/`
- **THEN** prior `.gitignore` contents SHALL NOT be modified or reordered

#### Scenario: `.gitignore` already has the entry
- **WHEN** user runs `cerbo init` in a directory where `.gitignore` already contains a line exactly matching `/cerbo/`
- **THEN** `.gitignore` SHALL NOT be modified

#### Scenario: Init on a vault containing a legacy index.json
- **WHEN** user runs `cerbo init` on a vault that already contains `.cerbo/index.json`
- **THEN** the command SHALL succeed
- **THEN** the file SHALL be left untouched and unread

### Requirement: Vault is directory with .cerbo/
The system SHALL treat any directory containing `.cerbo/` as a valid vault (synonymously, a **cerbo vault**). The vault root is the parent directory of `.cerbo/`.

#### Scenario: Detect vault
- **WHEN** the system scans for vaults
- **THEN** it looks for directories containing `.cerbo/` subdirectory
- **THEN** the vault name is derived from the directory name (or from `meta.ttl` if available)

#### Scenario: Vault and cerbo vault are synonyms
- **WHEN** documentation or user-facing messages refer to a "cerbo vault"
- **THEN** the term refers to the same concept as "vault" — a directory containing `.cerbo/`

### Requirement: Repository discovery by walk-up

The system SHALL provide a public helper that, given a starting directory, walks upward through ancestor directories until it finds one containing a `.cerbo/` subdirectory; the first such directory found SHALL be returned as the vault root. The walk SHALL stop at filesystem mount-point boundaries (detected via `stat::st_dev` changing between a directory and its parent) and at the filesystem root. If no `.cerbo/` is found, the helper SHALL return None, and callers SHALL surface a user-facing error of the form `not a cerbo vault (or any parent up to mount point)`. This helper SHALL be reusable across all cerbo commands that operate on the current repository.

#### Scenario: Repository at starting directory
- **WHEN** the starting directory itself contains a `.cerbo/` subdirectory
- **THEN** the helper returns that directory as the vault root

#### Scenario: Repository in an ancestor
- **WHEN** the starting directory is several levels below a directory containing `.cerbo/`
- **THEN** the helper walks up and returns the nearest ancestor containing `.cerbo/`

#### Scenario: No repository found
- **WHEN** no `.cerbo/` exists in the starting directory or any ancestor up to the filesystem root or a mount-point boundary
- **THEN** the helper returns None
- **THEN** callers SHALL exit non-zero with `not a cerbo vault (or any parent up to mount point)` on stderr

#### Scenario: Mount-point boundary stops the walk
- **WHEN** the walk would cross a filesystem mount-point boundary before finding `.cerbo/`
- **THEN** the helper stops at the boundary and returns None

### Requirement: CLI dispatch uses walk-up helper as default vault resolver
The CLI dispatch layer SHALL invoke the `vault-management` walk-up helper at startup (before command dispatch) and use the result as the default vault for all commands that operate on vault content. This requirement formalises the wiring between the existing walk-up helper and the CLI layer.

#### Scenario: Walk-up result passed to page commands
- **WHEN** the user runs `cerbo page list` (or any page subcommand) from inside a vault
- **THEN** the command operates on the vault discovered from CWD, not the global XDG config

#### Scenario: Walk-up result passed to resolve command
- **WHEN** the user runs `cerbo resolve <uuid>` from inside a vault
- **THEN** the command looks up the UUID within the CWD-discovered vault

#### Scenario: Walk-up result passed to import commands
- **WHEN** the user runs `cerbo import <url>` or `cerbo import-ontology <url>` from inside a vault
- **THEN** the imported object is stored in the CWD-discovered vault

### Requirement: vault_id_from_path helper
The system SHALL expose a public function `vault_id_from_path(ctx, root: &Path) -> Option<String>` in `cerbo_core::vault` that scans the registered vaults list and returns the ID of the first vault whose canonical path equals the canonical form of `root`.

#### Scenario: Match found
- **WHEN** `root` canonicalizes to the same path as a registered vault
- **THEN** the function returns `Some(vault_id)`

#### Scenario: No match
- **WHEN** no registered vault's canonical path equals the canonical form of `root`
- **THEN** the function returns `None`

### Requirement: vault list shows auto-registered vaults with (auto) marker
The `cerbo vault list` command SHALL display auto-registered vaults alongside manually registered vaults. Each auto-registered vault SHALL be visually distinguished with an `(auto)` marker appended to the vault name, and a vault whose folder no longer exists with a `(missing)` marker. In JSON output, each vault entry SHALL include an `is_auto` and a `missing` boolean field.

#### Scenario: Mixed vault list human output
- **WHEN** user runs `cerbo vault list` and both manual and auto vaults exist
- **THEN** manual vaults are shown without marker (e.g. `abc123: MyVault`)
- **THEN** auto vaults are shown with marker (e.g. `def456: notes (auto)`)

#### Scenario: Mixed vault list JSON output
- **WHEN** user runs `cerbo vault list --json`
- **THEN** each vault entry includes `"is_auto": true` or `"is_auto": false`

### Requirement: vault approve subcommand
The system SHALL provide `cerbo vault approve <ID> [--json]` as a `vault` subcommand that promotes an auto-registered vault to the manual registry.

#### Scenario: Successful promotion
- **WHEN** user runs `cerbo vault approve <id>` for an auto-registered vault
- **THEN** the vault appears in `cerbo vault list` without the `(auto)` marker
- **THEN** the vault no longer appears in the auto registry

#### Scenario: JSON output on approve
- **WHEN** user runs `cerbo vault approve <id> --json`
- **THEN** output is `{"success": true, "message": "..."}` on success

### Requirement: vault remove works on both registries
The system SHALL allow `cerbo vault remove <id>` to remove a vault from either the manual or auto registry, searching both files. The command SHALL succeed regardless of which file the vault is in.

#### Scenario: Remove manually registered vault
- **WHEN** user runs `cerbo vault remove <id>` for a vault in `vaults.toml`
- **THEN** the vault is removed from `vaults.toml`
- **THEN** the command succeeds

#### Scenario: Remove auto-registered vault
- **WHEN** user runs `cerbo vault remove <id>` for a vault in `vaults.auto.toml`
- **THEN** the vault is removed from `vaults.auto.toml`
- **THEN** the command succeeds

### Requirement: Remove vaults whose folder is gone
`cerbo vault remove` SHALL take a vault ID, a name or a path (as `cerbo vault path` does), and `cerbo vault remove --missing` SHALL remove every registered vault (manual or auto) whose folder no longer exists. Removing SHALL only unregister: no file SHALL be touched. When the active vault is removed, the first vault left SHALL become active.

#### Scenario: Scratch folder deleted
- **WHEN** an auto-registered vault's folder was deleted and the user runs `cerbo vault remove --missing`
- **THEN** it SHALL print `Removed <id>: <name>  <path>` and the vault SHALL no longer be listed
- **WHEN** the user runs it again
- **THEN** it SHALL print `No vault is missing its folder`

### Requirement: Remove a vault from the desktop
The vault selector SHALL show, on every row and without hover, a button that removes that vault from the list, and mark a vault whose folder is gone as "folder missing". When any vault is missing its folder, its footer SHALL offer "Remove missing (N)". Command mode SHALL list "Remove vault from list" for the open vault, and Vault info SHALL offer "Remove from list". Each SHALL ask first, naming the vault and saying its files stay (or that its folder no longer exists), and SHALL only unregister. When the open vault is removed, the vault the registry makes active SHALL open, or the window SHALL be left without a vault. Picking a missing vault in the selector SHALL ask to remove it instead of opening it.

#### Scenario: Remove from the selector
- **WHEN** the user clicks a row's remove button and confirms
- **THEN** the vault SHALL leave the list, its folder SHALL stay on disk, and the selector SHALL show again

#### Scenario: Clean up missing vaults
- **WHEN** two registered vaults have lost their folder and the user picks "Remove missing (2)" and confirms
- **THEN** both SHALL leave the list and the footer button SHALL disappear

#### Scenario: On a phone
- **WHEN** the window is 390px wide
- **THEN** the remove buttons and the confirmation's buttons SHALL be on screen, also when the confirmation is taller than the screen
