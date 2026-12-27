# vault-git-lfs Specification

## Purpose
TBD - created by archiving change.

## Requirements

### Requirement: LFS transfer
Cerbo SHALL upload and download LFS objects through the Git LFS batch API over HTTPS. For an HTTPS remote it SHALL use the remote's credentials. For an SSH remote (desktop) it SHALL first run `git-lfs-authenticate <path> <upload|download>` on the server over SSH, with the same key and host-key check as git, and use the endpoint and headers it returns; when the server has no `git-lfs-authenticate`, it SHALL fall back to the HTTPS URL of the same host and path with the HTTPS credentials. On push, every LFS object the pushed commits reference and the server lacks SHALL be uploaded before any ref is updated. On clone and sync, the LFS objects of the checked-out tree SHALL be downloaded.

#### Scenario: Upload before refs
- **WHEN** an LFS upload fails during sync
- **THEN** no ref on the remote SHALL be updated, and sync SHALL report which attachments failed

#### Scenario: Server without LFS
- **WHEN** the remote does not offer the LFS API
- **THEN** a push that includes attachments SHALL fail with an error saying the server has no LFS, and nothing SHALL be pushed

#### Scenario: Attachments over SSH
- **WHEN** a vault with `origin` `git@forge.example:u/notes.git` syncs a new attachment, and the forge answers `git-lfs-authenticate`
- **THEN** the attachment SHALL be uploaded to the endpoint the forge returned, with its token, before the branch is pushed

#### Scenario: Token from git-lfs-authenticate stays inside
- **WHEN** `git-lfs-authenticate` returns a token
- **THEN** the token SHALL be used only for that transfer and SHALL NOT be stored, logged or shown to an agent
