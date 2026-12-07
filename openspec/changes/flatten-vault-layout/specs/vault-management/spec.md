# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: Vault is directory with .cerbo/`
- TO: `### Requirement: Vault is directory with cerbo.toml`

## MODIFIED Requirements

### Requirement: Initialize vault
The system SHALL provide `cerbo init` command that initializes a new vault in the current
directory. The command SHALL create `cerbo.toml`, the `vault/` directory and `trash/`, and
bundled ontology objects (Schema.org, FOAF). The command SHALL ensure that the vault root
contains a `.gitignore` file with a line of exactly `/cerbo/`, so the materialised symlink
tree (see the `vault-symlink` capability) is never committed. `trash/` SHALL NOT be ignored:
trashed objects are vault data and travel with the vault.

#### Scenario: Initialize new vault
- **WHEN** user runs `cerbo init` in an empty directory
- **THEN** `cerbo.toml` is created
- **THEN** `vault/` directory is created
- **THEN** Schema.org ontology object is created in `vault/<uuid>/`
- **THEN** FOAF ontology object is created in `vault/<uuid>/`
- **THEN** `.gitignore` is created at the vault root containing the line `/cerbo/`
- **THEN** `.gitignore` does not contain a line ignoring `trash/`

#### Scenario: Re-run init on existing vault
- **WHEN** user runs `cerbo init` on a directory with existing `cerbo.toml`
- **THEN** the command SHALL succeed without error
- **THEN** existing objects SHALL NOT be deleted
- **THEN** existing `[prefixes]` in `cerbo.toml` SHALL NOT be overwritten

#### Scenario: Append `/cerbo/` to existing `.gitignore`
- **WHEN** user runs `cerbo init` in a directory where `.gitignore` exists and does NOT already contain a line exactly matching `/cerbo/`
- **THEN** the command appends a section to `.gitignore` containing a one-line comment (e.g. `# Cerbo symlink tree (regenerate with: cerbo symlink)`) followed by the line `/cerbo/`
- **THEN** prior `.gitignore` contents SHALL NOT be modified or reordered

#### Scenario: `.gitignore` already has the entry
- **WHEN** user runs `cerbo init` in a directory where `.gitignore` already contains a line exactly matching `/cerbo/`
- **THEN** `.gitignore` SHALL NOT be modified

#### Scenario: Init on a vault containing a legacy index.json
- **WHEN** user runs `cerbo init` on a vault whose root already contains `index.json`
- **THEN** the command SHALL succeed
- **THEN** the file SHALL be left untouched and unread

### Requirement: Vault is directory with cerbo.toml
The system SHALL treat any directory containing a `cerbo.toml` file as a valid vault (synonymously, a **cerbo vault**). The vault root is the directory holding `cerbo.toml`. A directory holding only the old `.cerbo/` layout SHALL NOT be treated as a vault, but SHALL be reported as needing migration.

#### Scenario: Detect vault
- **WHEN** the system scans for vaults
- **THEN** it looks for directories containing a `cerbo.toml` file
- **THEN** the vault name is derived from the directory name (or from `meta.ttl` if available)

#### Scenario: Vault and cerbo vault are synonyms
- **WHEN** documentation or user-facing messages refer to a "cerbo vault"
- **THEN** the term refers to the same concept as "vault" — a directory containing `cerbo.toml`

#### Scenario: Old layout found
- **WHEN** the system finds a directory with `.cerbo/vault.toml` and no `cerbo.toml`
- **THEN** it SHALL NOT open it as a vault, and SHALL report that it needs `cerbo migrate`

### Requirement: Repository discovery by walk-up

The system SHALL provide a public helper that, given a starting directory, walks upward through ancestor directories until it finds one containing a `cerbo.toml` file; the first such directory found SHALL be returned as the vault root. The walk SHALL stop at filesystem mount-point boundaries (detected via `stat::st_dev` changing between a directory and its parent) and at the filesystem root. If no `cerbo.toml` is found, the helper SHALL return None, and callers SHALL surface a user-facing error of the form `not a cerbo vault (or any parent up to mount point)`. This helper SHALL be reusable across all cerbo commands that operate on the current repository.

#### Scenario: Repository at starting directory
- **WHEN** the starting directory itself contains a `cerbo.toml` subdirectory
- **THEN** the helper returns that directory as the vault root

#### Scenario: Repository in an ancestor
- **WHEN** the starting directory is several levels below a directory containing `cerbo.toml`
- **THEN** the helper walks up and returns the nearest ancestor containing `cerbo.toml`

#### Scenario: No repository found
- **WHEN** no `cerbo.toml` exists in the starting directory or any ancestor up to the filesystem root or a mount-point boundary
- **THEN** the helper returns None
- **THEN** callers SHALL exit non-zero with `not a cerbo vault (or any parent up to mount point)` on stderr

#### Scenario: Mount-point boundary stops the walk
- **WHEN** the walk would cross a filesystem mount-point boundary before finding `cerbo.toml`
- **THEN** the helper stops at the boundary and returns None
