# Design

## Context

Today a vault is a folder with `.cerbo/`:
- `vault.toml` (the id);
- `ontology-map.toml` (prefixes);
- `objects/<uuid>/`;
- `trash/`, which is git-ignored.

UI layout, the agent change log, caches and indexes already live outside the vault, in the user config and cache dirs. Most code reaches object paths through `CerboContext::cerbo_dir()` and `objects_dir()`. A few places build `.cerbo/objects` by hand: `vault_symlink.rs`, `host_access.rs`, and frontend helpers such as `cerbo-uri.ts` and `attachment-drop.ts`.

See proposal.md for why the layout changes.

## Goals / Non-Goals

**Goals:**
- One place in `core` that knows the layout. No other code joins vault path segments by hand.
- Migration that can be interrupted at any point and resumed.
- The guide-file writer never damages user text.

**Non-Goals:**
- A compatibility reader for `.cerbo/`.
- Per-vault choice of layout.

## Decisions

### D1. Layout lives in one module

```
<vault root>/
├── cerbo.toml        id, [prefixes.*]
├── vault/<uuid>/     page.md, meta.ttl, annotations.ttl, view.toml, attachments
├── trash/<uuid>/     same shape, committed
├── README.md         user text + <!-- cerbo:begin --> index <!-- cerbo:end -->
├── AGENTS.md         user text + <!-- cerbo:begin --> agent guide <!-- cerbo:end -->
├── .gitignore        /cerbo/
├── .gitattributes    (written by add-vault-git)
└── cerbo/            symlink tree, local only
```

```mermaid
flowchart LR
  L[core::layout] --> C[CerboContext paths]
  L --> D[discovery: walk up to cerbo.toml]
  L --> H[host_access protected paths]
  L --> S[vault_symlink]
  L --> F[frontend via RPC: object path]
```

- `core::layout` exposes `config_file()`, `objects_dir()`, `trash_dir()`, `object_dir(uuid)` and `guide_files()`, plus `detect(root) -> Flat | Old | None`.
- `CerboContext::cerbo_dir()` is removed, so every caller is found by the compiler.
- The frontend stops building paths itself and asks the backend for an object's path.

Alternative considered: keep `cerbo_dir()` and point it at the root. Rejected: the name would lie, and hand-built `.cerbo/objects` strings would survive unnoticed.

### D2. `cerbo.toml` shape

```toml
id = "3f1c…"

[prefixes.schema]
namespace = "https://schema.org/"
ontology = "<uuid>"
```

- It is one file. The prefix tables keep the exact shape of `ontology-map.toml`, so the prefix-map code changes only its file path and the table it reads.
- Cerbo rewrites the file atomically and keeps unknown top-level keys, so later settings can be added without a migration.

### D3. Discovery by `cerbo.toml`

- The walk up stops at the first folder with a `cerbo.toml` file.
- It also notes a folder with `.cerbo/vault.toml` and no `cerbo.toml`, and returns `Old`. Callers then report "needs `cerbo migrate`" instead of "not a vault".
- A `cerbo.toml` that does not parse, or has no `id`, is an error naming the file. It is never silently skipped.

### D4. Guide-file blocks

- Parsing works by lines: exactly one `<!-- cerbo:begin -->` line followed later by one `<!-- cerbo:end -->` line. Any other shape means the file is not written and a warning is shown.
- A write replaces only the lines between the markers and goes through the existing atomic write.
- The README block is rendered from the metadata index (titles and folders), at most 1000 entries. It is re-rendered after page create, rename, move, trash and restore, and written only when its text changed.
- The AGENTS block is a template compiled into the binary, versioned with Cerbo.

### D5. Resumable migration

- Before moving anything, Cerbo writes `.cerbo/migrate.toml` with a `state` field (`started`, `objects-moved`, `done`).
- It checks the target paths first.
- Each object moves with one `rename(2)`. On a rerun, an object already in `vault/` and missing from `.cerbo/objects/` counts as moved. An object present in both places is an error, never a merge.
- `cerbo.toml` is written last but one, atomically. The final step removes `.cerbo/`.
- Same-filesystem renames keep it fast and atomic per object.
- The index is marked stale, so the next query rebuilds it (`semantic-graph-index` already handles a stale index).

### D6. Desktop flow and the git safety commit

```
open vault ──► detect(root)
                 │ Old
                 ▼
     ┌── vault root inside a foreign repo, or extra files? ──┐
     │ yes                                                    │ no
     ▼                                                        ▼
 "commit in your repo first;                   has its own repo? ── no ──► offer
  consider moving the vault"                        │ yes                  "Create repository
  [Migrate] [Cancel]                                ▼                       and migrate"
                                           [Migrate] [Cancel]         commit old state
                                                                      → migrate
                                                                      → commit migration
```

- The safety commit and the migration commit use `core::git` init and commit from `add-vault-git`, with `Cerbo-Trigger: migrate`.
- The migration commit stages moves together, so git shows them as renames.
- In implementation order, this step comes after `add-vault-git` groups 1 and 4. Until then, the dialog offers Migrate and Cancel only.

### D7. Trash is committed

- `trash/` is no longer ignored. A page trashed on one machine arrives trashed on another, and can be restored there.
- A trash move shows in git as a rename from `vault/<uuid>/` to `trash/<uuid>/`. Edit-versus-trash conflicts are handled by `add-vault-git`'s object-level conflict rule.

## Risks / Trade-offs

- [The vault root is more crowded than one dot folder] → This is the price of readability. A vault that sits inside a code project is advised to move into its own folder.
- [A user folder named `vault/` or `trash/` in an old vault blocks migration] → Migration refuses with the paths named, and the user renames that folder and reruns.
- [Committed trash grows the repository] → Emptying the trash deletes for real. LFS keeps attachment bytes out of git history.
- [Third-party tools that read `.cerbo/` break] → None known outside Cerbo. The man page STORAGE section documents the new layout.

## Migration Plan

1. Ship the layout module, discovery and `cerbo migrate` together, so a release never reads only half of a layout.
2. Migrate `test-vault/` and e2e fixtures in the same change.
3. Rollback: on an unreleased build, `git revert`. A migrated user vault can be put back by hand (rename `vault/` → `.cerbo/objects/` and so on). No tool is provided.
