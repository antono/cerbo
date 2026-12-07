# Tasks

## 1. Core and daemon

- [x] 1.1 `git::set_remote(root, url)` (D2): add, replace (drop `refs/remotes/origin/*` and the announced head), no-op on the same URL; refusals (not git-backed, stopped sync, bad URL); tests
- [x] 1.2 RPC `GitInit` and `GitRemote`, protocol 16; cerboid write path, person-only (`forbidden` for agents); tests in cerboid

## 2. CLI

- [x] 2.1 `cerbo git remote [URL] [--json]`, daemon-first with in-process fallback; man page `cli/man/cerbo.md`; CLI tests

## 3. Desktop

- [x] 3.1 Tauri commands `git_init` and `git_set_remote` (through the daemon link)
- [x] 3.2 Vault info Git section: Enable git (optional URL), Add remote, Change; reload info and git status; Sync after a remote is set or changed; vitest for the pure helpers
- [x] 3.3 e2e: enable git on a vault without git; add a remote (a local bare repository path, as `vault-git-sync.e2e.ts` uses), Sync pushes to it; an SSH URL shows the error

## 4. Verification

- [x] 4.1 `nix build .#cerbo .#cerbo-desktop .#cerboid`, `cargo test`, `bunx vitest run`, `bun run check`, e2e green; `openspec validate add-git-setup-in-vault-info --strict`
