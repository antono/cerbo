# vault-storage Specification

## Purpose
Defines the standard folder where Cerbo keeps vaults on a machine, how new and cloned vaults go there, and how a vault moves there.

## Requirements

### Requirement: Storage folder
Cerbo SHALL use a vault storage folder: the `vaults_dir` value of `storage.toml` in Cerbo's config folder when set, else `cerbo/vaults` under the platform data folder (`$XDG_DATA_HOME`, else `~/.local/share`, on Linux; the app's private data folder on Android). It SHALL be created on first use. A `storage.toml` that does not parse SHALL be an error naming the file.

#### Scenario: Default folder on Linux
- **WHEN** `XDG_DATA_HOME` is unset and `storage.toml` does not exist
- **THEN** the storage folder is `~/.local/share/cerbo/vaults`

#### Scenario: Override
- **WHEN** `storage.toml` holds `vaults_dir = "~/vaults"`
- **THEN** the storage folder is `vaults` in the home folder

### Requirement: Vault folder in storage
A vault Cerbo places in storage SHALL be in `<storage>/<slug>.cerbo/`, where `<slug>` is the vault name in lowercase with every run of characters other than letters and digits turned into one `-`. When that folder exists, the first free of `<slug>-2.cerbo`, `<slug>-3.cerbo`, … SHALL be used. Cerbo SHALL NOT derive a vault's name from a folder in storage; the registry name SHALL be its name.

#### Scenario: Two vaults with one name
- **WHEN** two vaults named `Notes` are created
- **THEN** they are in the folders `notes.cerbo` and `notes-2.cerbo`, and both are listed as `Notes`

### Requirement: Create a vault in storage
`cerbo vault create NAME [--path PATH]` SHALL create a flat-layout vault with a new id in `<storage>/<slug>.cerbo/`, or in `PATH` when given (a missing or empty folder whose name ends in `.cerbo`), and register it under `NAME`. The desktop "New vault" SHALL do the same, with the storage folder as default.

#### Scenario: Create
- **WHEN** the user runs `cerbo vault create Braindump`
- **THEN** `<storage>/braindump.cerbo/cerbo.toml` holds the new id, and `cerbo vault list` shows `<id>: Braindump`
- **THEN** the README block heading is `Braindump`

### Requirement: Clone into storage
`cerbo vault clone URL` without `PATH` SHALL clone into a staging folder inside storage and, after the checks of `vault-git` pass, rename it to `<storage>/<slug>.cerbo/`, the slug taken from the name. Without `--name`, the name SHALL be the URL's last path segment without `.git` and `.cerbo`. On failure the staging folder SHALL be removed and nothing SHALL be registered. An explicit `PATH` SHALL behave as before.

#### Scenario: Clone without a path
- **WHEN** the user runs `cerbo vault clone https://forge.example/antono/braindump.git`
- **THEN** the vault is in `<storage>/braindump.cerbo/` and registered as `braindump`

#### Scenario: Duplicate id
- **WHEN** the cloned vault's id is already registered
- **THEN** the clone fails naming the existing folder, and no folder is left in storage

### Requirement: Move a vault
`cerbo vault move VAULT [PATH]` SHALL move the vault's folder to `PATH` (default `<storage>/<slug>.cerbo/`) and update the registry and the active vault. It SHALL refuse, changing nothing, when the vault is inside another repository, when `PATH` exists and is not empty, when a sync is in progress, or when an agent session or a pending approval uses the vault. A move SHALL be resumable: after an interruption, rerunning it SHALL finish it, and no vault data SHALL exist only in a partial copy.

#### Scenario: Move into storage
- **WHEN** the vault `Braindump` in `~/Sync/Cerbo/Braindump` with its git repository is moved
- **THEN** it is in `<storage>/braindump.cerbo/`, `git log` there shows the same commits, `cerbo vault list` points to the new folder, and the old folder is gone

#### Scenario: Submodule vault
- **WHEN** the vault is a submodule of a code project
- **THEN** the move is refused and says the vault belongs to that repository

#### Scenario: Interrupted copy across filesystems
- **WHEN** a move across filesystems is interrupted while copying
- **THEN** the source folder is unchanged, and rerunning the move completes it

### Requirement: Desktop move offer
When the desktop app opens a vault outside storage that is not inside another repository, it SHALL offer to move it, with Move, Not now and Never. Never SHALL be remembered for that vault; Not now SHALL offer again on the next launch.

#### Scenario: Never
- **WHEN** the user chooses Never for a vault
- **THEN** the offer is not shown again for that vault

### Requirement: Show a vault's folder
`cerbo vault path VAULT` SHALL print the vault's folder. The desktop app SHALL offer "Show folder", opening it in the file manager, and SHALL show the storage folder in its About dialog (the app has no settings view).

#### Scenario: Path
- **WHEN** the user runs `cerbo vault path Braindump`
- **THEN** it prints `<storage>/braindump.cerbo`
