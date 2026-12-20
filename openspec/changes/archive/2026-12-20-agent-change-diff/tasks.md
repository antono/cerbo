## 1. Daemon

- [x] 1.1 `PageChanged` gains optional `before` / `after` (serde default, skipped when none); old feeds parse
- [x] 1.2 The write job reads the page/memory text before and after an agent write; left out for other kinds, trashed objects and texts over 256 KiB
- [x] 1.3 Tests: edit, create, database edit, old event without texts

## 2. Frontend

- [x] 2.1 `diff` as a direct dependency; `nix/bun.nix` regenerated
- [x] 2.2 `word-diff.ts` with unit tests
- [x] 2.3 `feed.ts`: the row keeps the first `before` and the last `after`; tests
- [x] 2.4 `app.diff`, `openDiff`, cleared by opening objects
- [x] 2.5 `ObjectDiff.svelte` and its place in `+page.svelte`; the feed row opens it

## 3. e2e and checks

- [x] 3.1 e2e on desktop and phone: open a row's diff, see del/ins, close it
- [x] 3.2 `nix build .#cerbo .#cerbo-desktop`, unit tests, svelte-check
