## 1. Backend

- [x] 1.1 In `src-tauri/src/index.rs`, send every changed object (and lost events) to a debounced worker that compares what the lists show of it and emits `vault-objects-changed { vaultId }` when that changed. Verify: unit test (create, save, rename, temp file, remove).

## 2. Frontend

- [x] 2.1 In `src/lib/stores.svelte.ts`, add `initVaultObjectEvents()`: on `vault-objects-changed` for the active vault, reload pages, vault objects, views and prefix map; start it from `src/routes/+layout.svelte`. Verify: `bun run check` and unit tests pass.

## 3. Tests

- [x] 3.1 e2e `e2e/specs/vault/outside-objects.e2e.ts`: a page written into the vault folder outside the app appears in the tree and a link to it turns resolved; renaming it in `meta.ttl` updates the tree; removing its folder removes it and the link turns broken. Desktop and phone runs. Verify: the spec passes with `nix build .#cerbo-desktop` and the e2e runner.
