# Vault Management

## Purpose
Manage vault initialization, discovery and registration.
## Requirements

### Requirement: Initialize vault
The system SHALL provide `cerbo init` as specified by the `vault-init` capability. The command SHALL ensure that the vault root contains a `.gitignore` file with the line `/cerbo/`, so the materialised symlink tree (see the `vault-symlink` capability) is never committed. It SHALL NOT ignore `trash/`, which is committed.

#### Scenario: Initialize new vault
- **WHEN** user runs `cerbo init NAME`
- **THEN** `cerbo.toml`, `vault/` and `trash/` are created in `./<slug>.cerbo/`
- **THEN** `.gitignore` is created at the vault root containing the line `/cerbo/`

#### Scenario: Append `/cerbo/` to existing `.gitignore`
- **WHEN** user runs `cerbo init` in a vault whose `.gitignore` exists and has no `/cerbo/` or `cerbo/` line
- **THEN** the command appends a one-line comment (`# Cerbo symlink tree (regenerate with: cerbo symlink)`) followed by the line `/cerbo/`
- **THEN** prior `.gitignore` contents SHALL NOT be modified or reordered

#### Scenario: `.gitignore` already has the entry
- **WHEN** user runs `cerbo init` in a vault whose `.gitignore` already has a `/cerbo/` or `cerbo/` line
- **THEN** `.gitignore` SHALL NOT be modified

### Requirement: Vault is a folder with cerbo.toml
The system SHALL treat a directory containing `cerbo.toml` as a vault (synonymously, a **cerbo vault**); that directory is the vault root. A directory with the old `.cerbo/` layout and no `cerbo.toml` SHALL NOT be opened; the error SHALL point to `cerbo migrate`.

#### Scenario: Detect vault
- **WHEN** the system checks whether a folder is a vault
- **THEN** it looks for `cerbo.toml` in that folder
- **THEN** the vault name is the registry name (an auto-registered vault is named after its folder, without `.cerbo`)

#### Scenario: Vault and cerbo vault are synonyms
- **WHEN** documentation or user-facing messages refer to a "cerbo vault"
- **THEN** the term refers to the same concept as "vault"

### Requirement: Repository discovery by walk-up

The system SHALL provide a public helper that, given a starting directory, walks upward through ancestor directories until it finds a vault or a folder with the old `.cerbo/` layout; it SHALL return that directory and which of the two it is. The walk SHALL stop at filesystem mount-point boundaries (detected via `stat::st_dev` changing between a directory and its parent) and at the filesystem root. If nothing is found, the helper SHALL return None, and callers that need a vault SHALL report that the folder is not inside a cerbo vault. This helper SHALL be reusable across all cerbo commands that operate on the current vault.

#### Scenario: Repository at starting directory
- **WHEN** the starting directory itself contains `cerbo.toml`
- **THEN** the helper returns that directory as the vault root

#### Scenario: Repository in an ancestor
- **WHEN** the starting directory is several levels below a directory containing `cerbo.toml`
- **THEN** the helper walks up and returns the nearest such ancestor

#### Scenario: Old layout stops the walk
- **WHEN** the nearest such ancestor has `.cerbo/` and no `cerbo.toml`
- **THEN** the helper returns it marked as the old layout
- **THEN** commands that use it fail with a pointer to `cerbo migrate`

#### Scenario: No repository found
- **WHEN** no vault exists in the starting directory or any ancestor up to the filesystem root or a mount-point boundary
- **THEN** the helper returns None

#### Scenario: Mount-point boundary stops the walk
- **WHEN** the walk would cross a filesystem mount-point boundary before finding a vault
- **THEN** the helper stops at the boundary and returns None

### Requirement: CLI dispatch uses walk-up helper as default vault resolver
The CLI dispatch layer SHALL invoke the `vault-management` walk-up helper at startup (before command dispatch) and use the result as the default vault for the commands that operate on vault content. This requirement formalises the wiring between the existing walk-up helper and the CLI layer.

#### Scenario: Walk-up result passed to page commands
- **WHEN** the user runs `cerbo page list` (or any page subcommand) from inside a vault
- **THEN** the command operates on the vault discovered from CWD, not the global XDG config

#### Scenario: Walk-up result passed to resolve command
- **WHEN** the user runs `cerbo resolve <uuid>` from inside a vault
- **THEN** the command looks up the UUID within the CWD-discovered vault

#### Scenario: Walk-up result passed to ontology import
- **WHEN** the user runs `cerbo import-ontology <url>` from inside a vault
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
- **THEN** output is the promoted vault as `{"id", "name", "path", "is_auto"}`, with `is_auto` false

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
