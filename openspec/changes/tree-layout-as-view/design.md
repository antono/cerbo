# Design

## Context

`core/src/tree.rs` reads and writes `TreeLayout { pinned, order }` from `<root>/tree.toml` (`layout::tree_file`). `core/src/view.rs` stores other views as objects: `meta.ttl` (class `schema:ItemList`, title, one `schema:hasPart` per referenced page) and `view.toml` (a list of nodes). The "All notes" view is built in and not an object.

## Goals / Non-Goals

**Goals:**
- One storage mechanism for all views; the layout syncs through git.
- No duplicate default views when two clones both make their first layout change.

**Non-Goals:**
- Letting the default view hide pages or hold page/query nodes.
- Several "all pages" views.

## Decisions

### D1. Derived uuid

The default view's uuid is UUIDv5 of the vault id (namespace: a fixed Cerbo UUID constant in `core::tree`). Every clone computes the same uuid, so two machines that each create the object produce the same path. Git merges them like any edit of one object, and the Turtle-aware merge of `add-vault-git` handles `meta.ttl`.

Alternative: a random uuid marked by a flag in `meta.ttl`. Rejected: two clones would create two objects, and something would have to merge or pick one.

### D2. File shapes

`meta.ttl`: class `schema:ItemList`, `schema:name "All notes"`, plus `cerbo:defaultView true` so a reader can tell it apart without knowing the vault id. No `schema:hasPart` triples: membership is "every page", so listing them would rewrite the file on every page create.

`view.toml`:
```toml
# Sidebar layout of All notes, written by Cerbo. Safe to edit by hand.
all_pages = true
pinned = ["projects/2026"]

[order]
"" = ["<uuid>", "notes/"]
```
`all_pages = true` marks the shape; `pinned` and `order` keep the exact meaning and validation of the old `tree.toml`. A `view.toml` with `all_pages = true` and any `nodes` is an error naming the file. So is a default view `view.toml` without `all_pages = true` (missing or `false`); like any unreadable layout, callers then write nothing.

### D3. When the object is written

Reading never creates anything: a missing object is an empty layout. The first write (create folder, set order, folder rename touching the layout, folder delete) creates `meta.ttl` and `view.toml` through the object writer, atomically. A layout write that leaves the layout empty still keeps the object (no delete-on-empty churn in git history).

### D4. Listing and protection

The view list returns the default view first, with its real uuid, whether or not the object exists yet; a client never needs to know whether it was written. Delete and trash of that uuid fail with "the default view cannot be deleted". View node edits on it fail the same way. `page_list` never returns it (it has no `page.md`, as today).

### D5. Moving the old file

- `cerbo migrate` (old layout): `.cerbo/tree.toml` → default view object, instead of `<root>/tree.toml`.
- `cerbo migrate` refuses an old vault that already has a `<root>/tree.toml`, like any other file in the way, and moves nothing. The old layout never wrote that file, so it is the user's; left in place, the first open of the flat vault would take it for a Cerbo leftover and move it into the committed default view.
- Flat vaults written by builds between `flatten-vault-layout` and this change may hold `<root>/tree.toml`. When such a vault is opened (desktop, cerboid registry, CLI vault resolution) and the default view object does not exist, Cerbo writes the object from the file and then removes the file. When both exist, the object wins and the file is left alone with a warning naming it.
- A `tree.toml` that does not parse is not moved; the error names the file, as today.

## Risks / Trade-offs

- [Both clones edit the order of the same folder] → a text conflict in `view.toml`, surfaced like any other conflict by sync. Rare, and resolvable with ours/theirs.
- [The vault id changes (copy refused by vault identity)] → the id is fixed per vault, so the uuid is stable.
