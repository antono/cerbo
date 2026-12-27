## ADDED Requirements

### Requirement: Set the remote
The user SHALL be able to set the `origin` remote of a git-backed vault, through `cerbo git remote URL` or the desktop app. The URL SHALL pass the same checks as `cerbo git init --remote`: https only, with no user name or token in the URL. When `origin` already points elsewhere, Cerbo SHALL replace its URL and drop the remote-tracking refs of the old remote. Setting the remote SHALL NOT push or fetch by itself. Agents SHALL NOT be able to set the remote.

#### Scenario: Add a remote
- **WHEN** the user runs `cerbo git remote https://forge.example/u/notes.git` in a git-backed vault without `origin`
- **THEN** `origin` SHALL be set to that URL, and nothing SHALL be pushed

#### Scenario: Change the remote
- **WHEN** `origin` points to `https://old.example/u/notes.git` and the user sets `https://forge.example/u/notes.git`
- **THEN** `origin` SHALL point to the new URL, and no ref under `refs/remotes/origin/` from the old remote SHALL remain

#### Scenario: Show the remote
- **WHEN** the user runs `cerbo git remote` without a URL
- **THEN** it SHALL print the `origin` URL, or `none` when there is no `origin`

#### Scenario: Refused URL
- **WHEN** the user sets `git@forge.example:u/notes.git` or `https://token@forge.example/u/notes.git`
- **THEN** the command SHALL fail with the same error as `cerbo git init --remote`, and `origin` SHALL be unchanged

#### Scenario: Not git-backed
- **WHEN** the user sets a remote on a vault that is not git-backed
- **THEN** the command SHALL fail and tell the user to enable git first

#### Scenario: Agent asks
- **WHEN** an agent's client sends the `git_remote` or `git_init` call
- **THEN** the daemon SHALL refuse it as forbidden and change nothing

### Requirement: Git setup in Vault info
The desktop Vault info dialog SHALL let the user enable git on a vault that is not git-backed, with an optional remote URL, add a remote to a git-backed vault without `origin`, and change the URL of `origin`. After a remote is set or changed, the app SHALL start Sync for the vault, asking for credentials when the remote needs them. The dialog and the git indicator SHALL show the new state without reopening the vault.

#### Scenario: Enable git from Vault info
- **WHEN** the user opens Vault info for a vault that is not git-backed and chooses Enable git without a URL
- **THEN** the vault SHALL become git-backed with one commit, and the dialog SHALL show its branch and one commit

#### Scenario: Enable git with a remote
- **WHEN** the user chooses Enable git and gives `https://forge.example/u/notes.git`
- **THEN** the vault SHALL become git-backed with `origin` set to that URL, and Sync SHALL start

#### Scenario: Add a remote from Vault info
- **WHEN** the vault is git-backed without `origin` and the user adds `https://forge.example/u/notes.git`
- **THEN** `origin` SHALL be shown with that URL, and Sync SHALL start

#### Scenario: Remote needs credentials
- **WHEN** Sync after adding a remote is refused for missing credentials
- **THEN** the app SHALL show its sign-in prompt, and the remote SHALL stay set whether or not the user signs in

#### Scenario: Refused URL in the dialog
- **WHEN** the user enters an SSH URL
- **THEN** the dialog SHALL show the error next to the field, and SHALL NOT change the vault
