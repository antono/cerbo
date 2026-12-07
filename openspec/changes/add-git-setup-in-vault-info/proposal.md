# Proposal

## Why

The Vault info dialog only says "This vault is not in git." for a vault without a repository, and shows "Remote: none" for a git-backed vault without `origin`. To start syncing, the user has to leave the app and run `cerbo git init --remote URL`. For a vault that already has a repository and no remote (a vault migrated with `cerbo migrate --git`, such as one moved off Syncthing), no command at all sets `origin`: the user has to run raw `git remote add`.

## What Changes

- Vault info shows **Enable git** for a vault that is not git-backed, with an optional remote URL. It creates the repository and the first commit, as `cerbo git init` does.
- Vault info shows **Add remote** for a git-backed vault without `origin`, and **Change** next to an existing `origin`. Both take an https URL and set `origin`.
- After a remote is added or changed, from either action, the app runs Sync right away (fetch, merge, push). It uses the existing sign-in prompt when the remote asks for credentials.
- New CLI command `cerbo git remote [URL]`: prints `origin`, or sets it when a URL is given. The man page documents it.
- New daemon calls `git_init` and `git_remote`, for people's clients only, run through the vault's write queue. Protocol 16.

## Capabilities

### New Capabilities
- None.

### Modified Capabilities
- `vault-git` (delta in `add-vault-git`, not archived): new requirements "Set the remote" and "Git setup in Vault info". "Enable git on an existing vault" is unchanged.

## Impact

- `core`: `git::set_remote` (checks the URL, refuses during a stopped sync, drops the old remote-tracking refs when the URL changes); RPC calls `GitInit` and `GitRemote`, protocol 16.
- `cerboid`: the two calls in the write path, person-only.
- `cli`: `cerbo git remote`; man page.
- `src-tauri` and frontend: commands `git_init` and `git_set_remote`; the Vault info Git section; Sync after a remote change; vitest and e2e.
