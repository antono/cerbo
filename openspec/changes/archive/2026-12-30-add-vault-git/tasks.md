# Tasks

## 1. Foundation

- [x] 1.1 Add `git2` (features `vendored-libgit2`, `vendored-openssl`, `https`, no `ssh`) to `core`; verify `nix build .#cerbo .#cerbo-desktop` succeeds
- [x] 1.2 Create `core::git` module skeleton: open the repo at the vault root without discovery, detect git-backed vault (plain, submodule, nested), git off when an outer repo tracks the vault files; requires `flatten-vault-layout`; unit tests with temp repos for each case
- [x] 1.3 `cerbo git init [--remote URL]`: create repo at the vault root, ensure `.gitignore` (`/cerbo/`) and `.gitattributes`, first commit with `Cerbo-Trigger: init`; tests: a second run fails unchanged, init refuses when an outer repo tracks the vault, and a stray root file stays out of the first commit
- [x] 1.4 Submodule handling: attach a detached HEAD to the branch when at or behind its tip, refuse commit/sync otherwise; git-dir paths from `repo.path()`; detect an empty uninitialised submodule and initialise only it; tests with a code-project repo holding the vault as a submodule at `notes/` (core and CLI; desktop and cerboid refuse such a vault saying its data is not fetched and never create a vault in it; the fetch offer in their UI is 9.6)
- [x] 1.5 Only vault data is committed: status lists other files as not vault data and they never block; test with a stray file at the repository root
- [x] 1.6 Test that no operation changes the outer repository (index, HEAD, submodule pointer)

## 2. Vault-term status

- [x] 2.1 Group changed paths by object, read kind/title from `meta.ttl` (HEAD for trashed); unit tests per kind
- [x] 2.2 Derive change kinds (created, edited, renamed, moved, retyped, annotated, trashed, restored) from triple diffs; tests for each, including combined rename+edit
- [x] 2.3 `cerbo git status [--json]`; man page entry in `cli/man/cerbo.md`; CLI test on a fixture vault

## 3. Commit message format

- [x] 3.1 Pure message builder: subject grouping, trailers, title escaping, body sanitising; tests for every spec scenario (incl. quote in title); build the init commit's message with it too (every object as `created`, plus the `Cerbo-File` trailers; today `init_message` in `core/src/git/init.rs` writes no `Cerbo-Object` trailers), with a test that `git log --grep=<uuid>` lists the init commit
- [x] 3.2 Subject shortening with property tests: ≤ 72 chars, named + `N more` equals total (e.g. 137 edited pages)
- [x] 3.3 Merge-commit subject and `Cerbo-Resolved` trailers; tests

## 4. Commit

- [x] 4.1 Commit all changes with author from git config or Cerbo settings; error when no identity; tests for "nothing to commit"
- [x] 4.2 Agent-write journal in cache dir, written from cerboid ops, cleared by each commit; test survives cerboid restart
- [x] 4.3 `cerbo git commit [-m BODY]` and `cerbo git log [--object UUID]`; man page; CLI tests verify trailers via `git log --format=%(trailers)`

## 5. LFS

- [x] 5.1 Write `.gitattributes` section (append-only, idempotent); tests for existing file and already-present rules
- [x] 5.2 Clean: pointer v1 + `.git/lfs/objects` store on commit; LFS-aware status (sha256 vs pointer oid); tests (`core::git::lfs::clean` in `commit_vault_data`; status in `core/tests/vault_git_lfs.rs`; an unchanged plain-blob attachment stays a plain blob)
- [x] 5.3 Smudge after checkout/merge from local store or batch download; "not downloaded" state when it fails; tests with a mock LFS server
- [x] 5.4 Pre-push batch upload, refs only after all uploads succeed; error when server has no LFS; tests with mock server
- [x] 5.5 Interop e2e: Cerbo push → `git clone` + `git lfs` bytes match, and the reverse; old plain-blob attachment stays readable

## 6. Credentials

- [x] 6.1 Credential store over `keyring`, keyed by `https://<host>`, store only after success; tests with a mock store
- [x] 6.2 git2 credential callback + LFS basic auth from the same store; CLI prompt and `CERBO_GIT_USERNAME`/`CERBO_GIT_TOKEN`; strip userinfo from shown URLs; tests
- [x] 6.3 `cerbo git logout <host>` and desktop settings entry; man page
- [ ] 6.4 Manual check against a Forgejo instance: clone private repo, push, LFS upload with a `write:repository` token
- [x] 6.5 Desktop Sync (also after commit and after resolving conflicts) and submodule Fetch ask for credentials (design D7): cerboid answers a person's `GitSync`/`VaultFetch` with `auth_required`, the window's sign-in dialog asks and the call runs again with `auth`; stored only after the whole operation worked; agents never pass credentials nor get asked; cerboid test against a mock HTTP remote, vitest for the retry flow

## 7. Clone

- [x] 7.1 `cerbo vault clone URL PATH`: empty-target check before network, clone into `PATH`, LFS fetch, register `PATH` with the id from `cerbo.toml`; an empty repo initialises a new vault; man page
- [x] 7.2 Refuse duplicate vault id naming the existing folder; refuse a repo without `cerbo.toml` (target left as before); keep an old-layout clone and offer migration; tests for each; tests for each
- [x] 7.3 Desktop "Add vault from git" dialog (URL, folder, credentials prompt, init confirmation); e2e test with a local bare repo

## 8. Fetch, sync, merge

- [x] 8.1 Fetch updating only remote refs; cerboid timer per open vault with `git.fetch_interval_minutes` (default 15, 0 off); test that working tree and branch are untouched
- [x] 8.2 `RemoteAhead` event once per new remote head (last announced oid in cache state); tests
- [x] 8.3 `ttl_merge` with `oxttl`: set merge, single-valued predicate rules, `dateModified` max, conflict on differing `schema:name`; table tests
- [x] 8.4 Sync: refuse with uncommitted changes, fast-forward or merge, Turtle post-processing, push, one retry on rejection, never force; tests against local bare repos
- [x] 8.5 Conflict state in `.git/cerbo-sync.toml`, resolve (ours/theirs/content), abort restores pre-sync state, resume after restart; tests incl. trashed-vs-edited
- [x] 8.6 Run git operations (including smudge) through the vault `WriteQueue`; test that a page write during sync lands after the merge and stays uncommitted
- [x] 8.7 `cerbo git sync`, `cerbo git resolve`, `cerbo git abort`, `cerbo git merge-ttl %O %A %B`; man page

## 9. Desktop UI

- [x] 9.1 Git status indicator (changes count, ahead/behind, last fetch time) for git-backed vaults only
- [x] 9.2 Commit dialog: subject + trailers at once, agent-drafted body with 30 s fallback, editable; e2e
- [x] 9.3 Remote-changes notification (in-app + OS when unfocused) with Sync button; e2e with a local bare repo
- [x] 9.4 Conflict list with take ours / take theirs / edit / ask agent, and abort; e2e
- [x] 9.5 Exit path commits uncommitted changes (`Cerbo-Trigger: exit`, 10 s budget), "Quit anyway / Cancel" on failure; e2e
- [x] 9.6 Uninitialised submodule in the desktop app and cerboid: opening such a vault shows that its data is not fetched and offers to fetch it (`core::git::init_submodule`); e2e with a local project repo
- [x] 9.7 "Not downloaded" attachments (spec "Missing attachment content"): wherever attachment bytes are served (desktop RPC, page rendering, attachment panel), check `core::git::lfs::is_not_downloaded` and return a "not downloaded" state instead of the pointer bytes; the page shows the attachment as not downloaded; e2e for "Offline after fetch" (merge with an unreachable LFS server, then a successful sync downloads it)

## 10. Agent tools

- [x] 10.1 MCP read tools `git_status`, `git_log`, `git_show`; only offered in git-backed vaults; tests
- [x] 10.2 `git_commit(body)` gated by permission (auto at once, approve with message + objects card, read refused); tests
- [x] 10.3 `git_sync` (auto pushes without asking, approve asks once before push), conflicts returned with base/local/remote texts; tests
- [x] 10.4 `git_resolve` with approval diff under `approve`, recorded in `Cerbo-Resolved`; tests
- [x] 10.5 Commit-message draft request (subject, trailers, page diffs capped at 64 KiB with omitted-page note); tests
- [x] 10.6 Reject URL/refspec/branch/force arguments; no token in any tool result; tests
- [x] 10.7 Update agent skill guide and AGENT PERMISSIONS man section (auto push without asking)
- [x] 10.8 MCP attachment reads report a not-downloaded attachment (`core::git::lfs::is_not_downloaded`) as "not downloaded" and never return its pointer text as content; tests

## 11. Verification

- [x] 11.1 `nix build .#cerbo .#cerbo-desktop`, `cargo test` in devshell, e2e suite green
- [x] 11.2 `openspec validate add-vault-git --strict` passes

## Workflow follow-up

- Archive the change after implementation with `/opsx-archive`.
