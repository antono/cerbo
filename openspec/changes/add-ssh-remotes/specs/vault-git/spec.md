## MODIFIED Requirements

### Requirement: Set the remote
The user SHALL be able to set the `origin` remote of a git-backed vault, through `cerbo git remote URL` or the desktop app. The URL SHALL pass the same checks as `cerbo git init --remote`: on the desktop an `https://` URL with no user name or token in it, or an SSH URL (`user@host:path` or `ssh://[user@]host[:port]/path`), whose user name is allowed because it names the SSH account, not a secret; on Android only `https://`. When `origin` already points elsewhere, Cerbo SHALL replace its URL and drop the remote-tracking refs of the old remote. Setting the remote SHALL NOT push or fetch by itself. Agents SHALL NOT be able to set the remote.

#### Scenario: Add a remote
- **WHEN** the user runs `cerbo git remote https://forge.example/u/notes.git` in a git-backed vault without `origin`
- **THEN** `origin` SHALL be set to that URL, and nothing SHALL be pushed

#### Scenario: Add an SSH remote
- **WHEN** the user runs `cerbo git remote git@forge.example:u/notes.git` on the desktop
- **THEN** `origin` SHALL be set to that URL as given, and nothing SHALL be pushed

#### Scenario: Change the remote
- **WHEN** `origin` points to `https://old.example/u/notes.git` and the user sets `https://forge.example/u/notes.git`
- **THEN** `origin` SHALL point to the new URL, and no ref under `refs/remotes/origin/` from the old remote SHALL remain

#### Scenario: Show the remote
- **WHEN** the user runs `cerbo git remote` without a URL
- **THEN** it SHALL print the `origin` URL, or `none` when there is no `origin`

#### Scenario: Refused URL
- **WHEN** the user sets `https://token@forge.example/u/notes.git`
- **THEN** the command SHALL fail with the same error as `cerbo git init --remote`, and `origin` SHALL be unchanged

#### Scenario: SSH on Android
- **WHEN** the user sets `git@forge.example:u/notes.git` in the Android app
- **THEN** the app SHALL refuse it with an error saying SSH remotes are desktop-only for now, and `origin` SHALL be unchanged

#### Scenario: Not git-backed
- **WHEN** the user sets a remote on a vault that is not git-backed
- **THEN** the command SHALL fail and tell the user to enable git first

#### Scenario: Agent asks
- **WHEN** an agent's client sends the `git_remote` or `git_init` call
- **THEN** the daemon SHALL refuse it as forbidden and change nothing

### Requirement: Git setup in Vault info
The desktop Vault info dialog SHALL let the user enable git on a vault that is not git-backed, with an optional remote URL, add a remote to a git-backed vault without `origin`, and change the URL of `origin`. Every remote URL field (here and in Clone vault) SHALL have a small HTTPS / SSH switch: the switch SHALL follow the type of the URL typed or pasted, and flipping it SHALL rewrite a URL of a known form into the other form (`https://host/owner/repo.git` ↔ `git@host:owner/repo.git`). After a remote is set or changed, the app SHALL start Sync for the vault, asking for credentials, a key passphrase or trust in a new host when the remote needs them. The dialog and the git indicator SHALL show the new state without reopening the vault.

#### Scenario: Enable git from Vault info
- **WHEN** the user opens Vault info for a vault that is not git-backed and chooses Enable git without a URL
- **THEN** the vault SHALL become git-backed with one commit, and the dialog SHALL show its branch and one commit

#### Scenario: Enable git with a remote
- **WHEN** the user chooses Enable git and gives `https://forge.example/u/notes.git`
- **THEN** the vault SHALL become git-backed with `origin` set to that URL, and Sync SHALL start

#### Scenario: Add a remote from Vault info
- **WHEN** the vault is git-backed without `origin` and the user adds `https://forge.example/u/notes.git`
- **THEN** `origin` SHALL be shown with that URL, and Sync SHALL start

#### Scenario: Pasted URL sets the switch
- **WHEN** the user pastes `git@forge.example:u/notes.git` into the URL field
- **THEN** the switch SHALL show SSH

#### Scenario: Flipping the switch
- **WHEN** the field holds `https://forge.example/u/notes.git` and the user flips the switch to SSH
- **THEN** the field SHALL hold `git@forge.example:u/notes.git`, and flipping back SHALL give `https://forge.example/u/notes.git`

#### Scenario: Flipping an unknown form
- **WHEN** the field holds `ssh://git@forge.example:2222/u/notes.git` and the user flips the switch to HTTPS
- **THEN** the field SHALL become `https://forge.example/u/notes.git`, dropping the SSH user and port

#### Scenario: Remote needs credentials
- **WHEN** Sync after adding a remote is refused for missing credentials
- **THEN** the app SHALL show its sign-in prompt, and the remote SHALL stay set whether or not the user signs in

#### Scenario: Refused URL in the dialog
- **WHEN** the user enters an `https://` URL holding a token
- **THEN** the dialog SHALL show the error next to the field, and SHALL NOT change the vault

### Requirement: Add a vault by cloning
The user SHALL be able to add a vault by giving a repository URL, `https://` or, on the desktop, SSH, and, optionally, a target folder that is missing or empty. Cerbo SHALL clone the repository into that folder, fetch the vault's LFS attachments, and register the vault with the id from `cerbo.toml`. Without a target folder the vault SHALL go into the vault storage, as defined by the `vault-storage` capability (change `add-vault-storage`, "Clone into storage"); the checks of this capability apply the same way.

#### Scenario: Clone a vault
- **WHEN** the user runs `cerbo vault clone https://forge.example/u/notes.git ~/notes`
- **THEN** `~/notes` SHALL hold the checked-out vault, registered with the id from `~/notes/cerbo.toml`

#### Scenario: Clone over SSH
- **WHEN** the user runs `cerbo vault clone git@forge.example:u/notes.git ~/notes` with a key in ssh-agent that the forge accepts
- **THEN** `~/notes` SHALL hold the checked-out vault with its attachments, and its `origin` SHALL be the SSH URL

#### Scenario: Target folder not empty
- **WHEN** the target folder exists and is not empty
- **THEN** clone SHALL fail before contacting the remote and SHALL NOT change the folder
