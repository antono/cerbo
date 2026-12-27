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
A vault Cerbo places in storage SHALL be in `<storage>/<slug>.cerbo/`. When that folder exists, the next free of `<slug>-2.cerbo`, `<slug>-3.cerbo`, … SHALL be used. The registry name SHALL stay the vault's name. On start, the CLI, `cerboid` and the desktop app SHALL rename every registered vault folder in storage named by its id to `<slug of its registry name>.cerbo`, with the resumable move, and point the registry at it.

#### Scenario: Two vaults with one name
- **WHEN** two vaults named `Notes` are created in storage
- **THEN** they are in `notes.cerbo` and `notes-2.cerbo`, and both are listed as `Notes`

#### Scenario: Id-named folder
- **WHEN** a vault `Braindump` is registered at `<storage>/<id>/`
- **THEN** after the next start it is at `<storage>/braindump.cerbo/`, with the same id and git history

### Requirement: Create a vault in storage
`cerbo vault create NAME [--path PATH]` SHALL create a flat-layout vault with a new id in `<storage>/<slug>.cerbo/`, or in `PATH` when given (missing or empty, its last component ending in `.cerbo`), and register it under `NAME`. The desktop "New vault" SHALL do the same, with the storage folder as default.

#### Scenario: Create
- **WHEN** the user runs `cerbo vault create Braindump`
- **THEN** `<storage>/braindump.cerbo/cerbo.toml` holds the new id, and `cerbo vault list` shows `<id>: Braindump`
- **THEN** the README block heading is `Braindump`

### Requirement: Clone into storage
`cerbo vault clone URL` without `PATH` SHALL clone into a staging folder inside storage and, after the checks of `vault-git` pass, rename it to `<storage>/<folder>/`, where the folder is named as in `vault-folder-name` "Folder name of a clone", with the `-2` rule when it is taken. On failure the staging folder SHALL be removed and nothing SHALL be registered.

#### Scenario: Clone without a path
- **WHEN** the user runs `cerbo vault clone https://forge.example/antono/braindump.cerbo.git`
- **THEN** the vault is in `<storage>/braindump.cerbo/` and registered as `braindump`

#### Scenario: Duplicate id
- **WHEN** the cloned vault's id is already registered
- **THEN** the clone fails naming the existing folder, and no folder is left in storage

### Requirement: Move a vault
`cerbo vault move VAULT [PATH]` SHALL move the vault's folder to `PATH` (default `<storage>/<slug>.cerbo/`; `PATH` SHALL end in `.cerbo`) and update the registry and the active vault. `VAULT` MAY also be the path of a vault folder that is not registered because it lacks the suffix; it is registered at `PATH` once moved. It SHALL refuse, changing nothing, when the vault is inside another repository, when `PATH` exists and is not empty, when a sync is in progress, or when an agent session or a pending approval uses the vault. A move SHALL be resumable.

#### Scenario: Move into storage
- **WHEN** the vault `Braindump` in `~/Sync/Cerbo/Braindump` with its git repository is moved
- **THEN** it is in `<storage>/braindump.cerbo/`, `git log` there shows the same commits, `cerbo vault list` points to the new folder, and the old folder is gone

#### Scenario: Rename in place
- **WHEN** the user runs `cerbo vault move ~/notes ~/notes.cerbo`
- **THEN** the folder is renamed and the vault is registered at `~/notes.cerbo`

#### Scenario: Submodule vault
- **WHEN** the vault is a submodule of a code project
- **THEN** the move is refused and says the vault belongs to that repository

#### Scenario: Interrupted copy across filesystems
- **WHEN** a move across filesystems is interrupted while copying
- **THEN** the source folder is unchanged, and rerunning the move completes it

### Requirement: Show a vault's folder
`cerbo vault path VAULT` SHALL print the vault's folder. The desktop app SHALL offer "Show folder", opening it in the file manager, and SHALL show the storage folder in its About dialog.

#### Scenario: Path
- **WHEN** the user runs `cerbo vault path Braindump`
- **THEN** it prints `<storage>/braindump.cerbo`

