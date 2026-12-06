# Design

## Context

The vault layout is already git-friendly:
- Indexes, embeddings, `state.toml` and cerboid's runtime files live in the cache, outside the vault.
- This change assumes the flat layout from `flatten-vault-layout`: `cerbo.toml`, `vault/`, `trash/` (committed), `README.md`, `AGENTS.md`, and the git-ignored `/cerbo/` symlink tree, all at the vault root.
- An object is `vault/<uuid>/` holding `page.md`, `meta.ttl`, `annotations.ttl`, `view.toml`, or an attachment file. A rename changes `meta.ttl`, not the path.
- `semantic-graph-index` already re-indexes objects changed behind its back, including by git.

cerboid owns writes. It has a per-vault `WriteQueue`, the approval queue, an event broadcast, and the agent permission levels `read` / `auto` / `approve`. The CLI talks to cerboid over RPC when it runs, and otherwise works on the vault directly.

Android has no `git` program, and its vault lives in app-private storage synced through git. See memory note "Android vault: app storage + git sync".

See proposal.md for motivation and the specs for the required behaviour.

## Goals / Non-Goals

**Goals:**
- One Rust git layer (`core::git`) used by cerboid, the CLI, the desktop app and later Android.
- Every git operation that changes the working tree is serialised with page writes.
- Merges of Cerbo's Turtle files never produce broken Turtle.
- Agents never touch credentials or raw git.

**Non-Goals:**
- SSH transport. `git2` is built without `ssh`, which also drops libssh2 from the Android build.
- Partial or lazy LFS download.
- Any git operation in a repository around the vault, including vaults whose files are tracked directly by such a repository.
- A merge UI richer than take ours / take theirs / edit / ask agent.

## Decisions

### D0. The repository is the vault root, one per vault

This is a hard rule chosen by the user: one vault, one repository, holding only vault data. With the flat layout from `flatten-vault-layout`, the vault root holds only vault files, so it is the repository root.

```
 standalone / Android          code project, submodule       code project, nested
 notes/  ◄── repo              myproject/                    myproject/
 ├── cerbo.toml                ├── src/                      ├── src/
 ├── vault/<uuid>/…            ├── .gitmodules               ├── .gitignore  (notes/)
 ├── trash/<ts>-<uuid>/…       └── notes/  ◄── submodule     └── notes/  ◄── own repo
 ├── README.md   AGENTS.md
 ├── .gitignore (/cerbo/)
 ├── .gitattributes
 └── cerbo/ (symlinks, local)
```

```mermaid
flowchart TB
  subgraph Outer["outer repo (user's, never touched)"]
    SRC[src/ …]
    GM[.gitmodules / .gitignore]
  end
  subgraph Vault["vault repo = vault root"]
    CT[cerbo.toml]
    OBJ["vault/&lt;uuid&gt;/…"]
    TR["trash/&lt;timestamp&gt;-&lt;uuid&gt;/…"]
    G[README.md · AGENTS.md]
  end
  Outer -. submodule or ignored .-> Vault
  Vault -->|push / fetch| Origin[(origin)]
```

What follows from it:
- **Commit scope.** Only vault data paths are committed. A user's code cannot be committed, because it sits in another repository, and stray files at the vault root are listed but never committed.
- **Open uses `Repository::open(vault_root)`, never discover.** Discover would walk up into an outer repository. If the vault root is not a repository root but an outer repository tracks its files, git is off and the error explains the rule.
- **Submodule HEAD.** `git submodule update` leaves the submodule detached. Opening the vault attaches it to the branch when HEAD equals the branch tip or is an ancestor of it. Commits on a detached HEAD are refused.
- **Submodule git directory.** A submodule's `.git` is a file pointing into `<outer>/.git/modules/…`. Every path inside the git directory (LFS store, `cerbo-sync.toml`) comes from `repo.path()`.
- **Empty submodule.** A registered vault whose folder is an outer `.gitmodules` entry with no checkout is offered initialisation. Only that submodule is fetched.
- **Old-layout repositories.** A clone whose root holds `.cerbo/vault.toml` is kept and handed to `flatten-vault-layout`'s migration. Its migration commit is pushed by the next sync.

Alternative considered: `.cerbo/` as the repository root. Rejected once the layout went flat: there is no `.cerbo/` any more, and the flat root is readable on a forge.

### D1. `git2` (libgit2), not `gix`

| Need | git2 | gix (upstream, late 2026) |
|---|---|---|
| clone, fetch | yes | yes |
| commit, status, tree diff | yes | yes |
| merge of commits | yes (`merge_commits`, `merge_trees`) | blobs and trees only; commit merge not done |
| push | yes | not started; tracking issue closed as "not planned" |
| Android build | vendored libgit2 + vendored OpenSSL | pure Rust |

Push and commit merge are the core of this change, so `gix` cannot carry it today. Push exists only in a third-party fork.

Build `git2` with `vendored-libgit2`, `vendored-openssl` and `https`, without `ssh`.

Alternative considered: `gix` for read paths plus `git2` for push and merge. Rejected: two object databases and two config readers for one repository, for no gain.

Sources:
- gitoxide status: <https://github.com/wyrd-company/beholder/issues/29>, <https://hysenlabs.com/projects/gitoxidelabs-gitoxide>, <https://docs.rs/crate/gitoxide/0.49.0/source/README.md>
- the fork that adds push: <https://github.com/iExalt/gitoxide/pull/20>

### D2. Where git runs

```
 desktop (Tauri) ─┐        ┌─ agent (ACP, bwrap sandbox)
 CLI ─────────────┤  RPC   │   MCP tools: git_status/log/show/commit/sync/resolve
                  ▼        ▼
 ┌────────────────── cerboid ─────────────────────────────┐
 │ GitService per vault                                    │
 │   fetch timer ──► RemoteAhead event ──► notification    │
 │   commit/sync/resolve ──► WriteQueue (same as pages)    │
 │   approve mode ──► Approvals                            │
 │   agent-write journal (cache dir)                       │
 └──────────────┬──────────────────────────────────────────┘
                ▼
 core::git ── git2 ── HTTPS ── origin (Forgejo/Gitea/GitHub/GitLab)
          └─ lfs ─── ureq ──── LFS batch API
          └─ ttl_merge ─ oxttl
          └─ creds ─── OS keyring
```

```mermaid
flowchart LR
  UI[Desktop / CLI] -->|RPC| D[cerboid GitService]
  A[Agent MCP tools] --> D
  D --> Q[WriteQueue]
  D --> AP[Approvals]
  D --> E[Events: RemoteAhead, SyncConflict]
  Q --> G[core::git]
  G --> R[(origin)]
  G --> L[(LFS server)]
  G --> K[(OS keyring)]
```

- `core::git` is a library with no daemon assumptions.
- cerboid hosts the fetch timer, the agent tools and the approvals.
- The CLI uses cerboid when it runs, and otherwise calls `core::git` under the existing vault lock, as page commands already do.
- The desktop app always goes through cerboid.

### D3. Status, commit and the "vault-term" view

- Status is computed by Cerbo, not taken raw from `git2::Repository::statuses`. LFS paths would otherwise all look modified (D6).
- Changed paths are grouped by `vault/<uuid>/` and `trash/<timestamp>-<uuid>/` (the uuid is the part after the timestamp). A move between them is `trashed` or `restored`. The kind and title come from the current `meta.ttl` (or the HEAD one for trashed objects).
- Changes come from comparing old and new triples: `schema:name` → renamed, `rdf:type` → retyped, the folder triple → moved. A `page.md` diff → edited, and an `annotations.ttl` diff → annotated.
- A commit stages everything (`git add -A` semantics), builds the tree with LFS pointers, and writes the message (D5). Author and committer come from git config, falling back to Cerbo settings.

### D4. Merge with Turtle-aware post-processing

`git2` does not expose libgit2's custom merge-driver API. So instead of registering a driver:

1. `merge_trees(base, ours, theirs)` gives an index, possibly with conflicts.
2. For every `*.ttl` path changed on both sides, whether git merged it or not, Cerbo re-merges with `ttl_merge`:
   - parse base, ours and theirs with `oxttl`;
   - result = base − (removed on either side) + (added on either side);
   - single-valued predicates (`schema:name`, `schema:dateModified`, `cerbo:slug`, …, from a fixed list) are resolved: `dateModified` takes the maximum, others conflict when both sides changed them differently;
   - the result is serialised with Cerbo's normal writer.
3. Text conflicts in `page.md` stay as index conflicts. They are surfaced as `SyncConflict` and resolved through the UI or `git_resolve`.
4. Delete/modify conflicts at object level (the folder gone on one side) are surfaced as "deleted on one side".
5. Sync state is kept in `cerbo-sync.toml` in the git directory (`repo.path()`), holding the pre-sync HEAD and the conflict list, so an abort can restore the pre-sync state and a restart can resume.

The `.gitattributes` `merge=cerbo-ttl` rule is a hint for people using the git CLI. A `cerbo git merge-ttl %O %A %B` subcommand can serve as their merge driver, and without one git falls back to a text merge.

Alternative considered: canonical one-triple-per-line N-Triples on disk, so line merges work. Rejected: it changes the storage format for every vault, and `dateModified` would still conflict.

### D5. Commit message builder

This is a pure function from (object changes, agent journal, trigger, body) to a string. It is tested in isolation against the spec's examples.

- Trailers are written last, with no blank lines inside the block, so `git interpret-trailers` and `%(trailers)` parse them.
- Lines starting with `Cerbo-` or `Co-authored-by:` are stripped from the body.
- The subject shortening algorithm follows the spec order and is checked with property tests: at most 72 characters, and the counts always add up.
- The `agents.cerbo.invalid` address uses the reserved `.invalid` TLD, so it can never reach a real mailbox.

### D6. LFS in-process

There is no mature Rust LFS crate:
- `git2-lfs` (gram-ax) needs a patched `git2`;
- `git2-lfs` (ejc3) is very early;
- the rustutils `git-lfs` port is experimental.

Cerbo implements the small subset it needs:
- **Clean (commit):** for an LFS path, take the SHA-256 of the file, copy it to `<git dir>/lfs/objects/aa/bb/<oid>`, and add a pointer blob (spec v1) to the index with `Index::add_frombuffer`.
- **Smudge (after checkout or merge):** for each pointer in the new tree, copy from the local store, or download through the batch API, then write the real bytes to the working tree. A failed download leaves the pointer, and the UI shows "not downloaded".
- **Status:** an LFS path is unchanged when SHA-256(working file) equals the oid in the HEAD pointer.
- **Pre-push:** collect the oids reachable from commits not on the remote, then batch `upload`. Refs are pushed only when every upload succeeds.
- **Transport:** `ureq` with rustls (already a dependency), with basic auth from the credential store.

The `lfs/objects` layout matches git-lfs, so the git CLI interoperates.

Sources:
- <https://github.com/gram-ax/git2-lfs>
- <https://github.com/ejc3/git2-lfs>
- <https://docs.rs/crate/git-lfs/0.5.0>
- LFS pointer and batch API spec: <https://github.com/git-lfs/git-lfs/tree/main/docs/api>

### D7. Credentials

- git2's `RemoteCallbacks::credentials` returns `Cred::userpass_plaintext(user, token)` from the store, keyed by `https://<host>`.
- On `401`, the callback asks the client through cerboid (a dialog event), or the CLI prompt / environment variables. Credentials are stored after success.
- Storage uses the `keyring` crate on desktop. On Android it uses the system secret manager: Android Keystore (a key held by Keystore encrypts the token at rest). The exact binding is chosen at implementation time.
- Forgejo accepts username plus token for git over HTTPS and for LFS. The token needs `read:repository`, plus `write:repository` for push.

Sources:
- <https://docs.codeberg.org/git/clone-commit-via-cli/>
- <https://docs.fedoraproject.org/fi/forge-documentation/using_http_auth/>
- <https://codeberg.org/forgejo/forgejo/pulls/12725>

### D8. Background fetch and notification

- cerboid runs one timer per open git-backed vault: fetch on open, then every `git.fetch_interval_minutes` (default 15, 0 = off).
- A fetch updates only `refs/remotes/origin/*`.
- When `origin/<branch>` moves to an oid not yet announced (the last announced oid is kept in the cache `state.toml`) and is not an ancestor of HEAD, cerboid emits `RemoteAhead { vault, count, subjects }`.
- `RemoteAhead` goes only to connections that subscribed with `remote_changes` (clients that show it to a person; never agents), and the head is noted as announced only after the event was written to such a connection; until then each fetch sends it again. `state.toml` changes go through `state::update` (process mutex + `state.toml.lock`), since fetch timers, the desktop and the CLI all write it.
- The desktop app shows an in-app notification with a Sync button, plus an OS notification when the window is not focused.

### D9. Agent attribution journal

- Each agent write in `ops.rs` that touches an object appends `(object uuid, agent)` to `<cache>/<vault-id>/git-journal.toml`.
- A commit reads the journal to fill in `by` and `Co-authored-by`, then clears the whole journal: a Cerbo commit holds every uncommitted vault-data change and runs in the vault write queue (or with no daemon), so after it no agent has written to any object "since the last commit". Clearing only the committed objects would keep entries for objects an agent wrote back unchanged, and later credit the agent for a person's edit.
- An agent commit under `approve` carries a fingerprint of the draft the person saw; under the queue and index gate the commit drafts again and is refused with a conflict when the draft differs (as a stale `base_version` is for a page edit).
- The desktop Commit dialog does the same for a person's commit: `git_draft_request` answers a `fingerprint` (the body-less message plus every changed page's diff), the dialog sends it back as `expected` of `git.commit`, and on a conflict it loads the draft request again and says what changed instead of committing.
- The agent that drafts a commit body runs in a text-only session (`session_create { text_only }`): no `cerbo` MCP server, no session socket, no Claude built-in tools, and every tool permission request refused without a card. The prompt quotes page titles and diffs as data between fences and tells the agent not to follow anything in them. A draft session that still shows a tool call is ended but not deleted, so the person can see it.
- It lives in the cache: per machine, never committed.

### D10. Commit at exit

- The Tauri exit path calls cerboid `git.commit { trigger: exit }` for each open git-backed vault with changes, with the template message and no agent call.
- A 10-second budget per vault applies. On failure, the "Quit anyway / Cancel" dialog from the spec is shown.
- The call carries its deadline (`deadline_ms`); cerboid refuses with `timed_out`, writing nothing, when the commit has not begun writing (index, tree, commit, branch) by then, so "not committed" is true when the dialog says it. The desktop waits 2 seconds past the budget for that answer; with no answer at all it says the commit may still complete and refreshes the git status instead of claiming the changes stay uncommitted.

## Risks / Trade-offs

- [Vendored OpenSSL makes Android and CI builds heavier] → Build `git2` without `ssh`, and cache the build in the nix derivation.
- [The hand-written LFS client can diverge from git-lfs] → Add an interop e2e test: push with Cerbo, clone with `git lfs`, compare bytes, and the reverse.
- [Triple merge needs the right list of single-valued predicates] → Keep a fixed list in code with tests. An unknown predicate is treated as multi-valued: the union is safe and never drops data.
- [Exit commit slows down quitting] → Template message only, no network, and a time limit.
- [Under `auto`, an agent pushes without asking] → The user's choice. It is listed in the AGENT PERMISSIONS man page section, and pushes are visible in history through `Cerbo-Trigger: agent` and `Co-authored-by`.
- [An agent with host access could run the `git` CLI on the vault] → Outside these tools' guarantee. It is already covered by the host-access rule that vault permission does not grant host access.

## Migration Plan

- No migration for existing vaults: git stays off until `cerbo git init` or a clone.
- `.gitattributes` is written on git enable or on first open of a cloned vault that lacks it.
- Rollback: remove the feature, and vaults remain ordinary folders with a `.git` directory.

## Open Questions

- The exact fixed list of single-valued predicates beyond `schema:name`, `schema:dateModified`, `schema:dateCreated` and `cerbo:slug`. To be settled when writing `ttl_merge` tests.
