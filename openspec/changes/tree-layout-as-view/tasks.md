# Tasks

## 1. Storage

- [x] 1.1 `core::tree`: default view uuid (UUIDv5 of vault id, fixed namespace constant), read/write `TreeLayout` from `vault/<uuid>/view.toml` (`all_pages = true`) with `meta.ttl` (ItemList, "All notes", `cerbo:defaultView true`, no hasPart); create on first write, never on read; tests incl. same uuid for the same vault id and no write on read
- [x] 1.2 Remove `layout::TREE_FILE`/`tree_file` from normal paths (keep only what migration needs); `rg tree.toml` finds only migration code, its tests and docs

## 2. Views

- [x] 2.1 `core::view`: list the default view first with its uuid whether or not it exists; refuse delete/trash and node edits on it; reject `all_pages = true` with `nodes`; tests
- [x] 2.2 Desktop and agent view tools work with the default view's real uuid (view switcher, remembered choice, MCP view tools); vitest/cerboid tests updated

## 3. Moving tree.toml

- [x] 3.1 `cerbo migrate` moves `.cerbo/tree.toml` into the default view object; migration tests updated (incl. resume)
- [x] 3.2 On vault open (desktop, cerboid registry, CLI resolution) move a leftover `<root>/tree.toml`; both-exist warning; broken file not moved; tests (core unit, cerboid daemon, CLI integration, desktop e2e `leftover-tree-toml`); `cerbo migrate` refuses an old vault with a `<root>/tree.toml`

## 4. Docs and verification

- [x] 4.1 Update `add-sidebar-ordering` (`vault-tree-layout` "Tree layout file") and `add-sidebar-views` (`vault-views` "Default view") delta text to point to `vault-tree-view` and `vault/` paths, and every other sibling delta that named `.cerbo/tree.toml` (`desktop-page-tree`, `desktop-tree-editing`, `desktop-view-switcher`, `agent-view-tools`)
- [x] 4.2 `cli/man/cerbo.md` STORAGE and folder sections, `docs/storage.md`, AGENTS block if it mentions the layout
- [x] 4.3 Git: test that the first folder in a git-backed vault commits `Cerbo-Object: view <uuid> created "All notes"`
- [x] 4.4 `nix build .#cerbo .#cerbo-desktop`, `cargo test`, `bunx vitest run`, e2e green; `openspec validate tree-layout-as-view --strict`
