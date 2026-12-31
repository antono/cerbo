# vault-git-lfs Specification

## Purpose

Keeps attachment files out of git history by storing them in Git LFS. Cerbo handles LFS in its own process, so clone, commit and sync work without the `git lfs` program and on Android. The repository stays usable with the standard `git lfs` CLI.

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

### Requirement: Which files go to LFS
Every file inside `vault/<uuid>/` or `trash/<timestamp>-<uuid>/` SHALL be stored in LFS, except Cerbo's text files: `page.md`, `meta.ttl`, `annotations.ttl` and `view.toml`. Files outside these folders SHALL NOT be stored in LFS. There SHALL be no size threshold.

#### Scenario: Image attachment
- **WHEN** attachment `map.png` is added to a git-backed vault and committed
- **THEN** git SHALL hold an LFS pointer for `map.png`, and the file's bytes SHALL be in the LFS store

#### Scenario: Page text
- **WHEN** a page is committed
- **THEN** its `page.md` and `meta.ttl` SHALL be stored as ordinary git blobs

### Requirement: gitattributes
When git is enabled on a vault, or a cloned vault lacks them, Cerbo SHALL write `.gitattributes` rules at the vault root. The rules SHALL mark the LFS files with `filter=lfs diff=lfs merge=lfs -text`, and mark `meta.ttl` and `annotations.ttl` with `merge=cerbo-ttl`. Lines already in the file SHALL be kept unchanged.

#### Scenario: Existing gitattributes
- **WHEN** the vault already has a `.gitattributes` with other rules
- **THEN** Cerbo SHALL append its section and SHALL NOT change or reorder the existing lines

#### Scenario: Rules already present
- **WHEN** `.gitattributes` already has Cerbo's rules
- **THEN** the file SHALL NOT be modified

### Requirement: Compatible with git-lfs
Pointer files and the local object store SHALL follow the Git LFS specification (pointer format version 1, SHA-256 oids, objects under `lfs/objects/` in the repository's git directory, which for a submodule is not `<vault root>/.git`). A clone made by `git` with `git lfs` SHALL check out the same attachment bytes Cerbo committed. Commits made with `git lfs` SHALL be read correctly by Cerbo.

#### Scenario: Clone with git CLI
- **WHEN** a vault pushed by Cerbo is cloned with `git clone` on a machine with `git lfs` installed
- **THEN** every attachment file SHALL have the same bytes as in the original vault

### Requirement: Missing attachment content
If an attachment's bytes cannot be downloaded, its working-tree file SHALL keep the pointer. The attachment SHALL be shown as "not downloaded" instead of as broken content. A later sync or an explicit fetch SHALL retry the download. The pointer SHALL never be committed as the attachment's content.

#### Scenario: Offline after fetch
- **WHEN** a merge brings a new attachment while the LFS server cannot be reached
- **THEN** the page SHALL show the attachment as not downloaded, and the next successful sync SHALL download it

### Requirement: Attachments already in git history
Attachment files that a repository already holds as ordinary blobs SHALL stay readable. Cerbo SHALL NOT rewrite history to move them into LFS. A later change to such a file SHALL be committed through LFS.

#### Scenario: Old plain blob
- **WHEN** a cloned vault has attachment `scan.pdf` committed as an ordinary blob before LFS rules existed
- **THEN** Cerbo SHALL check it out and show it normally, and SHALL leave the existing commits unchanged
