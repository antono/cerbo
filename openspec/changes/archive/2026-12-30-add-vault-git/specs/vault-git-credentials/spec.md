# Spec Delta

## Purpose

Defines how Cerbo authenticates to a git remote over HTTPS with a personal access token, where the token is stored, and how it is kept away from agents and out of the vault.

## ADDED Requirements

### Requirement: HTTPS token authentication
Cerbo SHALL authenticate to HTTPS remotes with HTTP basic auth: the account username and a personal access token used as the password. The same credentials SHALL be used for git and for LFS. This SHALL work with Forgejo, Gitea, GitHub and GitLab.

#### Scenario: Push to Forgejo
- **WHEN** a vault's `origin` is `https://forge.example/u/notes.git` on a Forgejo server, and the stored token has `write:repository` scope
- **THEN** sync SHALL push without asking for credentials

#### Scenario: Public clone
- **WHEN** a public repository is cloned and no credentials are stored for its host
- **THEN** the clone SHALL succeed without asking for credentials

### Requirement: Asking for credentials
When a remote answers that authentication is required and no stored credentials work, Cerbo SHALL ask the user for a username and token. The desktop app SHALL use a dialog, and the CLI SHALL ask on the terminal or read `CERBO_GIT_USERNAME` and `CERBO_GIT_TOKEN`. Cerbo SHALL store the credentials only after the operation succeeds with them.

#### Scenario: Wrong token
- **WHEN** the user enters a token that the remote rejects
- **THEN** the operation SHALL fail with an authentication error, nothing SHALL be stored, and the error SHALL say a token with write access is needed for push

#### Scenario: Headless with environment
- **WHEN** `cerbo git sync` runs without a terminal and `CERBO_GIT_USERNAME` and `CERBO_GIT_TOKEN` are set
- **THEN** sync SHALL use them and SHALL NOT prompt

### Requirement: Token storage
Tokens SHALL be stored in the operating system's credential store (Secret Service on Linux, Keychain on macOS, Credential Manager on Windows, Keystore-backed storage on Android). Each entry SHALL be keyed by remote scheme and host. Tokens SHALL NOT be written to the vault, to `.git/config`, to the remote URL, to logs, or to Cerbo's settings files.

#### Scenario: Token not in the URL
- **WHEN** credentials have been stored for a vault's remote
- **THEN** the `origin` URL in `.git/config` SHALL contain no username or token

#### Scenario: No credential store
- **WHEN** no OS credential store is available
- **THEN** Cerbo SHALL use the credentials for the current operation only, and SHALL say that they will not be remembered

### Requirement: Forget credentials
The user SHALL be able to remove stored credentials for a host from the desktop settings and with `cerbo git logout <host>`.

#### Scenario: Logout
- **WHEN** the user runs `cerbo git logout forge.example`
- **THEN** the stored entry for that host SHALL be removed, and the next push SHALL ask for credentials again

### Requirement: Credentials never reach agents
Git network operations SHALL run in Cerbo's own process, not in an agent's sandbox. No agent tool, tool result, event or log an agent can read SHALL contain a token. Remote URLs shown to agents SHALL have any userinfo removed.

#### Scenario: Agent syncs
- **WHEN** an agent calls the sync tool
- **THEN** Cerbo SHALL perform the push with the stored token, and the tool result SHALL contain no token or credential

#### Scenario: URL with embedded token
- **WHEN** an `origin` URL contains `user:token@`
- **THEN** status and tool results SHALL show the URL without `user:token@`
