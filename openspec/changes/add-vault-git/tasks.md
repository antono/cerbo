# Tasks

## 1. Foundation

- [ ] 1.1 Add `git2` (features `vendored-libgit2`, `vendored-openssl`, `https`, no `ssh`) to `core`; verify `nix build .#cerbo .#cerbo-desktop` succeeds
- [ ] 1.2 Create `core::git` module skeleton: open the repo at the vault root without discovery, detect git-backed vault (plain, submodule, nested), git off when an outer repo tracks the vault files; requires `flatten-vault-layout`; unit tests with temp repos for each case
- [ ] 1.3 `cerbo git init [--remote URL]`: create repo at the vault root, ensure `.gitignore` (`/cerbo/`) and `.gitattributes`, first commit with `Cerbo-Trigger: init`; tests: a second run fails unchanged, init refuses when an outer repo tracks the vault, and a stray root file stays out of the first commit
- [ ] 1.4 Submodule handling: attach a detached HEAD to the branch when at or behind its tip, refuse commit/sync otherwise; git-dir paths from `repo.path()`; detect an empty uninitialised submodule and initialise only it; tests with a code-project repo holding the vault as a submodule at `notes/`
- [ ] 1.5 Only vault data is committed: status lists other files as not vault data and they never block; test with a stray file at the repository root
- [ ] 1.6 Test that no operation changes the outer repository (index, HEAD, submodule pointer)

## 2. Vault-term status

- [ ] 2.1 Group changed paths by object, read kind/title from `meta.ttl` (HEAD for trashed); unit tests per kind
- [ ] 2.2 Derive change kinds (created, edited, renamed, moved, retyped, annotated, trashed, restored) from triple diffs; tests for each, including combined rename+edit
- [ ] 2.3 `cerbo git status [--json]`; man page entry in `cli/man/cerbo.md`; CLI test on a fixture vault

## 3. Commit message format

- [ ] 3.1 Pure message builder: subject grouping, trailers, title escaping, body sanitising; tests for every spec scenario (incl. quote in title)
- [ ] 3.2 Subject shortening with property tests: ≤ 72 chars, named + `N more` equals total (e.g. 137 edited pages)
- [ ] 3.3 Merge-commit subject and `Cerbo-Resolved` trailers; tests

## 4. Commit

- [ ] 4.1 Commit all changes with author from git config or Cerbo settings; error when no identity; tests for "nothing to commit"
- [ ] 4.2 Agent-write journal in cache dir, written from cerboid ops, cleared per committed object; test survives cerboid restart
- [ ] 4.3 `cerbo git commit [-m BODY]` and `cerbo git log [--object UUID]`; man page; CLI tests verify trailers via `git log --format=%(trailers)`

## 5. LFS

- [ ] 5.1 Write `.gitattributes` section (append-only, idempotent); tests for existing file and already-present rules
- [ ] 5.2 Clean: pointer v1 + `.git/lfs/objects` store on commit; LFS-aware status (sha256 vs pointer oid); tests
- [ ] 5.3 Smudge after checkout/merge from local store or batch download; "not downloaded" state when it fails; tests with a mock LFS server
- [ ] 5.4 Pre-push batch upload, refs only after all uploads succeed; error when server has no LFS; tests with mock server
- [ ] 5.5 Interop e2e: Cerbo push → `git clone` + `git lfs` bytes match, and the reverse; old plain-blob attachment stays readable

## 6. Credentials

- [ ] 6.1 Credential store over `keyring`, keyed by `https://<host>`, store only after success; tests with a mock store
- [ ] 6.2 git2 credential callback + LFS basic auth from the same store; CLI prompt and `CERBO_GIT_USERNAME`/`CERBO_GIT_TOKEN`; strip userinfo from shown URLs; tests
- [ ] 6.3 `cerbo git logout <host>` and desktop settings entry; man page
- [ ] 6.4 Manual check against a Forgejo instance: clone private repo, push, LFS upload with a `write:repository` token

## 7. Clone

- [ ] 7.1 `cerbo vault clone URL PATH`: empty-target check before network, clone into `PATH`, LFS fetch, register `PATH` with the id from `cerbo.toml`; an empty repo initialises a new vault; man page
- [ ] 7.2 Refuse duplicate vault id naming the existing folder; refuse a repo without `cerbo.toml` (target left as before); keep an old-layout clone and offer migration; tests for each; tests for each
- [ ] 7.3 Desktop "Add vault from git" dialog (URL, folder, credentials prompt, init confirmation); e2e test with a local bare repo

## 8. Fetch, sync, merge

- [ ] 8.1 Fetch updating only remote refs; cerboid timer per open vault with `git.fetch_interval_minutes` (default 15, 0 off); test that working tree and branch are untouched
- [ ] 8.2 `RemoteAhead` event once per new remote head (last announced oid in cache state); tests
- [ ] 8.3 `ttl_merge` with `oxttl`: set merge, single-valued predicate rules, `dateModified` max, conflict on differing `schema:name`; table tests
- [ ] 8.4 Sync: refuse with uncommitted changes, fast-forward or merge, Turtle post-processing, push, one retry on rejection, never force; tests against local bare repos
- [ ] 8.5 Conflict state in `.git/cerbo-sync.toml`, resolve (ours/theirs/content), abort restores pre-sync state, resume after restart; tests incl. trashed-vs-edited
- [ ] 8.6 Run git operations through the vault `WriteQueue`; test that a page write during sync lands after the merge and stays uncommitted
- [ ] 8.7 `cerbo git sync`, `cerbo git resolve`, `cerbo git abort`, `cerbo git merge-ttl %O %A %B`; man page

## 9. Desktop UI

- [ ] 9.1 Git status indicator (changes count, ahead/behind, last fetch time) for git-backed vaults only
- [ ] 9.2 Commit dialog: subject + trailers at once, agent-drafted body with 30 s fallback, editable; e2e
- [ ] 9.3 Remote-changes notification (in-app + OS when unfocused) with Sync button; e2e with a local bare repo
- [ ] 9.4 Conflict list with take ours / take theirs / edit / ask agent, and abort; e2e
- [ ] 9.5 Exit path commits uncommitted changes (`Cerbo-Trigger: exit`, 10 s budget), "Quit anyway / Cancel" on failure; e2e

## 10. Agent tools

- [ ] 10.1 MCP read tools `git_status`, `git_log`, `git_show`; only offered in git-backed vaults; tests
- [ ] 10.2 `git_commit(body)` gated by permission (auto at once, approve with message + objects card, read refused); tests
- [ ] 10.3 `git_sync` (auto pushes without asking, approve asks once before push), conflicts returned with base/local/remote texts; tests
- [ ] 10.4 `git_resolve` with approval diff under `approve`, recorded in `Cerbo-Resolved`; tests
- [ ] 10.5 Commit-message draft request (subject, trailers, page diffs capped at 64 KiB with omitted-page note); tests
- [ ] 10.6 Reject URL/refspec/branch/force arguments; no token in any tool result; tests
- [ ] 10.7 Update agent skill guide and AGENT PERMISSIONS man section (auto push without asking)

## 11. Verification

- [ ] 11.1 `nix build .#cerbo .#cerbo-desktop`, `cargo test` in devshell, e2e suite green
- [ ] 11.2 `openspec validate add-vault-git --strict` passes

## Workflow follow-up

- Archive the change after implementation with `/opsx-archive`.
