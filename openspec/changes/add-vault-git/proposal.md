# Proposal

## Why

A vault has to move between machines, including the Android app, which has no
shared storage and no `git` program. People also want a history of what changed
and who changed it, a person or an agent. Git gives both. The vault layout
already suits it: indexes live in the cache, uuid paths keep renames from moving
files, and the index picks up changes that arrive through git.

## What Changes

- Hard rule: one vault, one repository, holding only vault data, rooted at the
  vault root. This builds on `flatten-vault-layout`: a remote shows
  `cerbo.toml`, `vault/`, `trash/`, `README.md` and `AGENTS.md`. In a code
  project, the vault folder can be a submodule or a nested repository ignored
  by the project. Cerbo never touches the outer repository.
- Add a vault by cloning a git repository (`cerbo vault clone`, and "Add vault
  from git" in the desktop app). A clone of a vault already registered on this
  machine is refused, and the error names the folder where that vault already is.
- Commit on request: a Commit button, with the message drafted by the agent.
  When the app closes with uncommitted changes, it commits them.
- A commit message format: a plain subject a person can read, an optional body
  written by the agent, and trailers that Cerbo writes. The trailers name every
  Cerbo object that changed, with its uuid, kind, title and what changed.
- Sync is manual: fetch, merge, push. Cerbo fetches in the background and
  notifies the user when the remote has new commits, but never merges on its
  own.
- Merging `meta.ttl` and `annotations.ttl` triple by triple, with rules for
  single-valued properties (`dateModified` takes the later value). Text
  conflicts in `page.md` go to the agent, or to the user, to resolve.
- Agent git tools: status, history, commit and sync. Under the vault's `auto`
  permission they run without asking; under `approve` they wait for approval.
  Everything goes to `main`.
- HTTPS with a personal access token (username plus token), stored in the OS
  keyring. This works with Forgejo, Gitea, GitHub and GitLab. The agent never
  sees the token.
- Attachments are stored in Git LFS by Cerbo's own in-process LFS client, which
  stays compatible with the `git lfs` CLI.
- Git runs in-process through `git2` (libgit2), so the same code works on
  desktop, in the CLI and on Android.

## Capabilities

### New Capabilities

- `vault-git`: git-backed vaults: one repository per vault rooted at
  the vault root, submodule handling, cloning old-layout vaults, clone to add, status, commit, background
  fetch with notification, manual sync, merge and conflicts, `.ttl` merge.
- `vault-git-commit-message`: the commit message format: subject, body and
  `Cerbo-*` trailers.
- `vault-git-credentials`: HTTPS token auth, the keyring, and keeping
  credentials away from agents.
- `vault-git-lfs`: attachments in Git LFS, `.gitattributes`, and the
  in-process LFS client.
- `agent-vault-git`: the git tools an agent gets, and how vault permission
  gates them.

### Modified Capabilities

- `application-lifecycle`: the exit path commits uncommitted vault changes
  before the app quits.

## Non-goals

- SSH remotes and SSH keys (a later change may add them).
- Agent branches, pull requests, and any merge into `main` other than sync.
- Automatic merge or automatic push without a user or agent action.
- Size-based LFS rules: every attachment goes to LFS.
- Rewriting pushed history. Only local commits that have not been pushed yet
  may be rebased.
- Choosing which hosting service to use, or creating repositories on it.
- Vaults whose data is tracked directly by a bigger repository (for example a
  code project): Cerbo leaves git there to the user.
- Updating a code project's submodule pointer.

## Impact

- New dependency `git2` (libgit2, with vendored OpenSSL for Android), plus an
  HTTP client for LFS.
- New `core::git` module. cerboid runs git operations through its write queue
  and approvals, and broadcasts new events (`RemoteAhead`, `SyncConflict`).
- CLI: a `cerbo vault clone` command and a `cerbo git` group (status, commit,
  sync, log). Every one of them goes into `cli/man/cerbo.md`.
- Desktop: a Commit/Sync control, a notification for remote changes, conflict
  resolution UI, and a git step in "Add vault".
- MCP: new agent tools and an update to the agent skill guide.
- Vault files: `.gitattributes` is written when git is enabled. Depends on
  `flatten-vault-layout`, which must land first.
