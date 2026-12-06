# Proposal

## Why

After `flatten-vault-layout`, the sidebar layout lives in `tree.toml` at the vault root. `add-vault-git` commits only vault data (`cerbo.toml`, `vault/`, `trash/`, `README.md`, `AGENTS.md`, `.gitignore`, `.gitattributes`), so the layout is not synced: folder order and empty folders made on one machine are missing on another.

The vault already has views: objects in `vault/<uuid>/` with a `view.toml`, synced like any other object. The built-in "All notes" view is the one exception. It is not an object, and its layout sits in a special file. Making it an object removes the special file and gets it synced for free.

## What Changes

- The "All notes" default view becomes a view object in `vault/<uuid>/`, like every other view. Its uuid is derived from the vault id, so every clone gets the same object.
- Its `view.toml` holds the layout that `tree.toml` held: `pinned` folders and `order` lists. It always shows every page, placed by `virtualPath`. The layout only orders rows and adds empty folders; it never hides a page.
- The object is written on the first layout change (create folder, reorder, rename, delete folder). A vault without it shows the default order, exactly as a vault without `tree.toml` does today.
- **BREAKING** `tree.toml` is no longer read or written. `cerbo migrate` moves `.cerbo/tree.toml` into the default view object, and so does opening a flat vault that still has `<root>/tree.toml` (from builds made between `flatten-vault-layout` and this change); the root file is then removed.
- The default view cannot be deleted or trashed. Its nodes cannot be edited through the view tools, because it has no nodes; only the folder layout operations change it.

## Capabilities

### New Capabilities
- `vault-tree-view`: where the sidebar layout of the default view is stored (a view object with a derived uuid), how it is created, what it shows, and how the old `tree.toml` is moved into it.

### Modified Capabilities
- None in `openspec/specs/`. The requirements this change replaces live in changes that are not archived yet: "Tree layout file" in `add-sidebar-ordering` (`vault-tree-layout`) and "Default view" in `add-sidebar-views` (`vault-views`). Their delta text is updated in place to point here, so the archived specs agree.

## Impact

- `core/src/tree.rs` (storage moves from `tree.toml` to the default view object), `core/src/view.rs` (listing, delete refusal), `core/src/layout.rs` (`TREE_FILE` removed), `core/src/layout_migration.rs` (move into the object), vault open (move a leftover root `tree.toml`).
- `src-tauri`, `cerboid` and the frontend read the layout through the same calls; only paths in comments and tests change.
- `cli/man/cerbo.md` STORAGE and folder sections; `docs/storage.md`.
- Git: the layout is now an object, so it shows in `cerbo git status` and commit trailers as `view <uuid> edited "All notes"`.
