# vault-layout-migration Specification

## Purpose
Moves a vault from the old layout, where everything sits under a hidden `.cerbo/` folder, to the flat layout (`cerbo.toml`, `vault/`, `trash/`, `README.md`, `AGENTS.md` at the vault root). The move is explicit, can be resumed, and is offered in the desktop app with a git safety commit first.

## Requirements

### Requirement: Migrate command
`cerbo migrate` SHALL convert the vault at the current or given path from the old layout to the flat layout. `.cerbo/vault.toml` and the prefixes of `.cerbo/ontology-map.toml` become `cerbo.toml`. `.cerbo/objects/<uuid>/` becomes `vault/<uuid>/`, and `.cerbo/trash/` becomes `trash/`. The `/.cerbo/trash/` line leaves `.gitignore`, the guide files get their blocks, and the empty `.cerbo/` is removed. Ids and object files SHALL be kept byte for byte.

#### Scenario: Migrate a vault
- **WHEN** the user runs `cerbo migrate` in a vault with `.cerbo/vault.toml` holding id `X` and 137 objects
- **THEN** `cerbo.toml` SHALL hold id `X`, `vault/` SHALL hold the 137 object folders with unchanged files, and `.cerbo/` SHALL no longer exist

#### Scenario: Registry and caches
- **WHEN** a registered vault is migrated
- **THEN** it SHALL stay registered at the same path with the same id, and its index SHALL be rebuilt before the next query

#### Scenario: Already flat
- **WHEN** `cerbo migrate` runs in a vault that has `cerbo.toml` and no `.cerbo/`
- **THEN** the command SHALL report that there is nothing to migrate and SHALL change nothing
### Requirement: Migration refuses to overwrite
Migration SHALL check the target paths before moving anything. If `cerbo.toml`, `vault/` or `trash/` already exist with content that did not come from an interrupted migration, it SHALL fail. The error SHALL name the paths in the way, and nothing SHALL be moved.

#### Scenario: Existing vault folder
- **WHEN** the vault root already holds a user folder named `vault/` and the old `.cerbo/`
- **THEN** `cerbo migrate` SHALL fail naming `vault/`, and no file SHALL be moved
### Requirement: Vaults from before the URI change are refused
A vault made by a Cerbo from before `unify-cerbo-uris` (30 November 2026) keeps its prefix map in `.cerbo/ontology-map.json` and names its pages `cerbo://objects/<uuid>` with `cerbo://ontology/` terms, which no reader understands. Migration SHALL refuse such a vault before anything moves, and before `--git` creates a repository or commits. The error SHALL say the vault is from before 30 November 2026, name what showed it (the JSON map, the number of pages with old addresses) and advise importing its notes again with `cerbo import-vault`. The desktop dialog SHALL show the same reason and offer Cancel only.

#### Scenario: Vault from before 30 November 2026
- **WHEN** the user runs `cerbo migrate` in an old-layout vault that has `.cerbo/ontology-map.json`
- **THEN** it SHALL fail naming `.cerbo/ontology-map.json` and `cerbo import-vault`, no file SHALL be moved and no repository SHALL be created
- **AND** the desktop migration dialog for that vault SHALL show the reason with Cancel as its only button
### Requirement: Interrupted migration resumes
Migration SHALL record its progress so that running `cerbo migrate` again after a crash or power loss finishes the job. No object SHALL be lost or duplicated. Until the migration finishes, the vault SHALL NOT be opened.

#### Scenario: Crash midway
- **WHEN** migration stops after moving half of the objects, and the user runs `cerbo migrate` again
- **THEN** the remaining objects SHALL be moved, and the vault SHALL end up exactly as if migration had run once
### Requirement: Old layout is not read
Apart from migration, Cerbo SHALL NOT read the old layout. Every command and the desktop app SHALL treat an old-layout folder as needing migration, and SHALL point to `cerbo migrate` or the migration dialog.

#### Scenario: CLI on an old vault
- **WHEN** the user runs `cerbo page list` in an old-layout vault
- **THEN** the command SHALL fail with an error that names `cerbo migrate`
### Requirement: Migration offered in the desktop app
When the desktop app opens a vault folder with the old layout, it SHALL show a migration dialog explaining the new layout, with Migrate and Cancel. Cancel SHALL leave the folder untouched and the vault closed.

#### Scenario: Open an old vault
- **WHEN** the user opens a registered vault that has `.cerbo/` and no `cerbo.toml`
- **THEN** the migration dialog SHALL appear before any page is shown

#### Scenario: Cancel
- **WHEN** the user chooses Cancel in the migration dialog
- **THEN** no file SHALL change and the vault SHALL stay closed
### Requirement: Safety commit before migration
When the vault root is not inside any git repository and holds only vault files (`.cerbo/`, the `cerbo/` symlink tree, `.gitignore`, `.gitattributes`), the migration dialog SHALL first offer to create a repository at the vault root and commit the current state. After migrating, it SHALL commit the migration. Both commits SHALL carry `Cerbo-Trigger: migrate`. `cerbo migrate --git` SHALL do the same in the CLI.

#### Scenario: No repository yet
- **WHEN** the user opens an old-layout vault that is not in a git repository and chooses Create repository and Migrate
- **THEN** the repository SHALL hold two commits: the old layout as it was, then `Migrate vault to flat layout`, in which the object moves appear as renames

#### Scenario: Migrate without repository
- **WHEN** the user declines creating a repository and chooses Migrate
- **THEN** the vault SHALL be migrated with no repository created
### Requirement: Migration inside another repository
When the vault root is inside a git repository Cerbo does not own (for example a code project), or holds files that are not vault files, Cerbo SHALL NOT create a repository or commit. The dialog SHALL ask the user to commit in their repository first, say which files the flat layout puts at the vault root, and recommend moving the vault to its own folder.

#### Scenario: Vault at a code project root
- **WHEN** an old-layout vault's root is the root of a code project's repository
- **THEN** the dialog SHALL NOT offer to create a repository or commit, and SHALL show the recommendation; Migrate SHALL still be available after the user confirms

#### Scenario: Other files next to the vault
- **WHEN** an old-layout vault is not in any repository but its root also holds `notes.txt`
- **THEN** the dialog SHALL NOT offer to create a repository, and SHALL recommend moving the vault to its own folder
