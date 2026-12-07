# Design

## Context

- `core::git::init(root, remote, author)` already creates the repository, sets `origin`, writes `.gitignore`/`.gitattributes` and commits. Only the CLI calls it, in-process.
- Nothing sets `origin` on an existing repository.
- The desktop reaches git through cerboid: commit, sync, resolve and abort go through the vault's write queue, so they never race agent writes.
- The background fetch timer checks `is_git_backed` and `origin` at every tick, so a vault that gains a repository or a remote starts fetching without a restart.

## Decisions

### D1. Two daemon calls, person-only, in the write queue

- `GitInit { vault, remote }` runs `git::init` with the identity from git config, else from Cerbo's settings. The answer is the init report: `branch`, `commit`, `remote`, `other_files`.
- `GitRemote { vault, url }` runs `git::set_remote`. The answer is `{ "remote": "<url shown>", "changed": bool }`.
- Both are writes: they wait in the queue behind agent writes. Init commits, and a remote change must not land halfway through a sync.
- Both are refused to agents with `forbidden`, like `git_abort`. Creating a repository and choosing where vault data is pushed are the person's decisions, and no agent tool offers them.
- Adding the calls raises `PROTOCOL_VERSION` to 16. An older daemon is replaced by the client (`restart-stale-daemon`).

### D2. `set_remote`

- The URL goes through `check_remote_url`: no SSH, no user name or token in the URL.
- It is refused on a vault that is not git-backed, and while a sync is stopped on conflicts.
- Same URL as now: nothing changes, `changed: false`.
- No `origin` yet: `origin` is added.
- Another URL: the URL is replaced, and the refs under `refs/remotes/origin/` are deleted. Ahead and behind counts against the old repository would be wrong for the new one, and the next fetch fills them again.
- The vault's "announced remote head" entry in the cache is cleared too, so a head of the new remote is announced.
- A submodule vault may set its own `origin`. The outer project's `.gitmodules` is not changed. The CLI says so.

### D3. Desktop flow

```
Vault info → Git
  not git-backed ── [Enable git]  URL (optional) ── git_init ─┬─ URL given → Sync
  git, no origin ── [Add remote]  URL ───────────── git_set_remote ─→ Sync
  git, origin ───── origin URL  [Change] ────────── git_set_remote ─→ Sync (if changed)
```

- The URL field is inline in the Git section. Enter confirms, Esc cancels editing without closing the dialog.
- After success, the dialog reloads `vault_info` and `refreshGitStatus`, so the git indicator appears without reopening the vault.
- Sync is the existing `runSync`. Its sign-in prompt, conflict view and notices work as they do for the Sync button. A failed Sync does not undo the remote. The error shows where Sync errors usually show.
- Init with an uncommitted-identity problem (no git identity, no Cerbo identity) shows the error text inline. Nothing is created (`git::init` already guarantees this).

### D4. CLI

- `cerbo git remote` prints the `origin` URL, or `none`. `--json` gives `{"remote": "<url>"|null}`.
- `cerbo git remote URL` sets it. It goes daemon-first (`daemon::vault_call`), like `git commit`, with an in-process fallback when no daemon serves the vault. Output: `Remote origin: <url>; nothing was pushed (cerbo git sync)`. `--json` gives `{"remote", "changed"}`.
- The CLI does not sync on its own: `cerbo git sync` is one command away, and a script that only sets the remote should not reach the network.

## Risks / Trade-offs

- [Changing `origin` to an unrelated repository and syncing merges two unrelated histories] → Sync merges them over an empty base, as it already does. Files on both sides stop the sync with conflicts, and nothing is pushed before they are resolved. The Change field shows the current URL, so a typo is visible before confirming.
- [A remote that needs credentials] → handled by the existing sign-in prompt (PAT, stored in the OS keyring).
