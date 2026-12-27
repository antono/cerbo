# vault-folder-name Specification

## Purpose
Defines how a vault's folder and its git repository are named, and what Cerbo does with a vault folder that does not follow the convention.

## Requirements

### Requirement: Vault folder suffix
Every vault folder SHALL be named `<slug>.cerbo`, and a vault's git repository on a forge SHOULD be named `<slug>.cerbo.git`. Cerbo SHALL NOT open, register, auto-register or serve a folder holding `cerbo.toml` whose name does not end in `.cerbo`; the error SHALL name the folder and the name it should get, and the command that renames it.

#### Scenario: Folder without the suffix
- **WHEN** the user runs `cerbo page list` inside `~/notes/` holding `cerbo.toml`
- **THEN** the command fails saying the vault folder must end in `.cerbo`, suggests `~/notes.cerbo`, and nothing is registered

#### Scenario: Folder with the suffix
- **WHEN** the user runs `cerbo page list` inside `~/notes.cerbo/`
- **THEN** the vault is found and auto-registered as before
### Requirement: Vaults inside another repository are exempt
A vault inside another git repository (a submodule, a repository nested in another, or a folder tracked by an outer repository) SHALL be exempt from the suffix rule: it is opened, registered and served whatever its folder is named, and Cerbo SHALL never change the outer repository.

#### Scenario: Submodule vault without the suffix
- **WHEN** the vault is the submodule `docs/notes` of a code project
- **THEN** it is found, registered and opened as before, and no rename is asked for
### Requirement: Slug from the vault name
The slug SHALL be the vault name in lowercase, with every run of characters that are not letters or digits replaced by one `-`, and leading and trailing `-` removed. Letters of any script SHALL be kept. A name that leaves an empty slug SHALL be refused. The vault's name for people SHALL stay the name as given, in the registry and the README heading.

#### Scenario: Name with spaces
- **WHEN** a vault is created with the name `My Notes`
- **THEN** its folder is `my-notes.cerbo` and it is listed as `My Notes`

#### Scenario: Name without letters or digits
- **WHEN** a vault is created with the name `!!!`
- **THEN** creation is refused and nothing is written
### Requirement: Folder name of a clone
`cerbo vault clone URL` without `PATH` SHALL name the folder after the URL's last path segment without `.git`, with `.cerbo` added when it does not already end in `.cerbo`. Without `--name`, the vault's name SHALL be that segment without `.git` and `.cerbo`.

#### Scenario: Conventional URL
- **WHEN** the user runs `cerbo vault clone https://forge.example/antono/braindump.cerbo.git`
- **THEN** the vault is in `<storage>/braindump.cerbo/`, registered as `braindump`, with no warning
### Requirement: Warning for a repository without the suffix
When the clone URL does not end in `.cerbo.git` (or `.cerbo`), `cerbo vault clone` SHALL still clone and SHALL print a warning advising to rename the repository to `<slug>.cerbo.git`.

#### Scenario: URL without the suffix
- **WHEN** the user runs `cerbo vault clone https://forge.example/antono/braindump.git`
- **THEN** the vault is in `<storage>/braindump.cerbo/` and a warning advises renaming the repository to `braindump.cerbo.git`
### Requirement: Clone path must end in .cerbo
An explicit `PATH` of `cerbo vault clone` SHALL be refused, before the remote is contacted, unless its last component ends in `.cerbo`.

#### Scenario: Path without the suffix
- **WHEN** the user runs `cerbo vault clone <URL> ~/braindump`
- **THEN** the command fails before contacting the remote and suggests `~/braindump.cerbo`
### Requirement: Rename a vault with its folder
`cerbo vault rename VAULT NAME` and Rename in the desktop Vault info SHALL change the vault's registry name and its README heading, and SHALL always rename its folder to `<new slug>.cerbo` in the same parent folder (in storage, with the `-2` rule of `vault-storage` when the slug is taken). The folder rename SHALL use the resumable move of `cerbo vault move`. When the slug does not change, or the vault is inside another repository, only the name and the heading SHALL change.

#### Scenario: Rename
- **WHEN** the user runs `cerbo vault rename braindump "Second Brain"`
- **THEN** the folder is `second-brain.cerbo`, `cerbo vault list` shows `Second Brain` at the new path, and the README heading is `Second Brain`

#### Scenario: Rename a submodule vault
- **WHEN** the user renames the submodule vault `docs/notes` to `Ideas`
- **THEN** the registry name and README heading are `Ideas`, the folder stays `docs/notes`, and the outer repository is unchanged

#### Scenario: Rename outside storage onto an existing folder
- **WHEN** the vault is `~/Code/x/notes.cerbo` and `~/Code/x/ideas.cerbo` exists
- **THEN** renaming the vault to `Ideas` is refused naming the existing folder, and nothing changes
### Requirement: Required rename in the desktop app
When the desktop app opens a registered vault whose folder lacks the suffix, it SHALL show a dialog naming the current folder and the new one, with Rename folder and Cancel; Cancel SHALL leave the vault closed. The dialog SHALL be reachable on a phone-sized window.

#### Scenario: Rename from the dialog
- **WHEN** the user picks the vault in `~/Sync/Notes` and chooses Rename folder
- **THEN** the folder becomes `~/Sync/notes.cerbo`, the registry points there, and the vault opens
