# vault-git-credentials Specification

## Purpose
TBD - created by archiving change.

## Requirements

### Requirement: SSH key authentication
On the desktop, Cerbo SHALL authenticate to SSH remotes with the user's SSH key: first every key ssh-agent offers (through `SSH_AUTH_SOCK`), then the key files `~/.ssh/id_ed25519`, `~/.ssh/id_ecdsa` and `~/.ssh/id_rsa` that exist, in that order. The SSH user SHALL be the one in the URL, `git` when the URL has none. Cerbo SHALL NOT read `~/.ssh/config`. Cerbo SHALL NOT copy, store or send a private key anywhere but to the SSH server's authentication. When no key is accepted, the operation SHALL fail with an error naming the host and saying which keys were tried and that the public key must be added to the forge account.

#### Scenario: Key in ssh-agent
- **WHEN** a vault's `origin` is `git@forge.example:u/notes.git` and ssh-agent holds a key the forge accepts
- **THEN** sync SHALL fetch and push without asking anything

#### Scenario: No accepted key
- **WHEN** no agent key and no key file is accepted by the server
- **THEN** sync SHALL fail with an error naming `forge.example` and the keys tried, and nothing SHALL be pushed

#### Scenario: Agent syncs over SSH
- **WHEN** an agent calls the sync tool for a vault with an SSH `origin`
- **THEN** Cerbo SHALL authenticate in its own process, and the tool result SHALL contain no key, passphrase or key path
### Requirement: Key passphrase
When the only usable key file is encrypted, Cerbo SHALL ask for its passphrase: the desktop app in a dialog naming the key file, the CLI on the terminal or from `CERBO_SSH_PASSPHRASE`. cerboid SHALL keep a passphrase that worked in memory until it exits, so background fetch works, and SHALL NOT write it anywhere. A wrong passphrase SHALL be asked again; cancelling SHALL fail the operation with nothing changed.

#### Scenario: Encrypted key
- **WHEN** ssh-agent is not running and `~/.ssh/id_ed25519` has a passphrase
- **THEN** the desktop app SHALL ask for the passphrase of `~/.ssh/id_ed25519`, and sync SHALL go on with it

#### Scenario: Background fetch after the passphrase
- **WHEN** the passphrase was given once since cerboid started
- **THEN** background fetch SHALL use the key without asking again

#### Scenario: Background fetch without the passphrase
- **WHEN** a background fetch needs a passphrase nobody has given yet
- **THEN** the fetch SHALL be skipped without a prompt, and the next Sync the user starts SHALL ask
### Requirement: SSH host key check
Before authenticating, Cerbo SHALL check the server's host key against `~/.ssh/known_hosts` (hashed entries and non-standard ports included). A known matching key SHALL be accepted silently. An unknown host SHALL be asked about, showing the host and the key's SHA256 fingerprint: in a dialog on the desktop, on the terminal in the CLI. On yes Cerbo SHALL append the key to `~/.ssh/known_hosts` and go on; on no the operation SHALL fail with nothing changed. A host whose key differs from the known one SHALL be refused with an error that says the key changed, and Cerbo SHALL NOT offer to replace it. A run that cannot ask (cerboid's background fetch, the CLI without a terminal) SHALL refuse an unknown host.

#### Scenario: First connection
- **WHEN** the user syncs to `git@forge.example:u/notes.git` and `forge.example` is not in `known_hosts`
- **THEN** the app SHALL show `forge.example` with its SHA256 fingerprint, and on yes SHALL add it to `known_hosts` and finish the sync

#### Scenario: Changed host key
- **WHEN** the key `forge.example` presents differs from its entry in `known_hosts`
- **THEN** the operation SHALL fail with an error saying the host key changed, and `known_hosts` SHALL be unchanged

#### Scenario: Unknown host in the background
- **WHEN** background fetch reaches a host not in `known_hosts`
- **THEN** the fetch SHALL fail without asking and without changing `known_hosts`
