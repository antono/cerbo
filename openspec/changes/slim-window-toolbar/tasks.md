# Tasks

## 1. Toolbar

- [x] 1.1 Remove path, title and type from `WindowToolbar.svelte`; set `document.title`; search becomes an icon; move "+" after the tree toggle
- [x] 1.2 Page menu entries first in ⋯ (when a page is open); save dot on ⋯; drop `git.sync` from ⋯
- [x] 1.3 Git indicator: no "fetched" text; pending ↑/↓ highlight; remove `GitSyncButton.svelte`

## 2. Commit & sync

- [x] 2.1 `CommitDialog.svelte` → Commit & sync dialog (D3) with status line and explanation; vitest for the pure mode helper
- [x] 2.2 `runSync` opens the dialog on uncommitted changes in the active vault

## 3. Vault info

- [x] 3.1 `vault_stats.rs`: size buckets (D4); Rust test
- [x] 3.2 `VaultInfoDialog.svelte`: header, stacked bar with legend, object chips; vitest for the bar segments

## 4. Verification

- [x] 4.1 Update e2e selectors (title via `document.title`, removed Sync button, search icon)
- [x] 4.2 `cargo test -p cerbo-core vault_stats`, `bunx vitest run`, `bun run check`, affected e2e incl. phone; `openspec validate slim-window-toolbar --strict`
