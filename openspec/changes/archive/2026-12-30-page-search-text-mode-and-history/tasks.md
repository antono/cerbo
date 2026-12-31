## 1. Search history in core

- [x] 1.1 `core/src/search_history.rs`: TOML file format, `record`, `ranked`, `clear`; `now` passed in; atomic write; bad TOML counts as empty
- [x] 1.2 Unit tests: frecency weights and order, trimming to 10 visits / 200 objects, broken file, clear

## 2. Desktop / Android commands

- [x] 2.1 `search_history_read`, `search_history_record`, `search_history_clear` Tauri commands (vault cache folder), registered for desktop and Android
- [x] 2.2 `search_text_hybrid(query, limit)` in `src-tauri/src/semantic.rs`: ticket + `IndexGate`, `Superseded` for stale calls, no embedding refresh, embedder only when the model is cached
- [x] 2.3 Rust tests: stale ticket returns `Superseded`; no cached model → word hits and a note, no download

## 3. Objects mode ranking

- [x] 3.1 `search-results.ts`: `ё`/`е` and case folding, match tiers, history rank, pages before others, title; empty query lists history first, then today's order
- [x] 3.2 vitest: tiers, tie broken by history, empty box with and without history, gone/unopenable history entries skipped

## 4. Search box UI

- [x] 4.1 `command-mode.ts`: `searchMode()` with `?` for text, `withSearchMode(query, mode)`; vitest
- [x] 4.2 `search-history.ts`: load ranked list on open, record on open (fire-and-forget), update in memory
- [x] 4.3 `GlobalSearch.svelte`: Text button in the mode bar, footer hint, Text results list (title, section, snippet with bold words), busy mark, note line, debounce 150 ms and latest-answer-wins
- [x] 4.4 Record every hit opened from Objects or Text mode
- [x] 4.5 "Clear search history" action in `actions.ts`

## 5. e2e (desktop and phone)

- [x] 5.1 Objects mode: start-of-title before middle; `ё` found by `е`
- [x] 5.2 Empty box: a page opened from search twice comes first and is selected; after "Clear search history" vault order returns
- [x] 5.3 Text mode: `?` prefix and button; a page found by a word only in its text, with snippet; switching modes keeps the text
- [x] 5.4 Phone size (`asPhone()`): mode bar buttons and Text hits reachable (`expectOnScreen`), list scrolls to end, tapping a Text hit opens the page

## 6. Wrap-up

- [x] 6.1 `openspec validate page-search-text-mode-and-history --strict`
- [x] 6.2 `cargo test --workspace`, `bun run test`, `nix build .#cerbo .#cerbo-desktop`, e2e (2026-12-30: vitest, svelte-check, cargo test and nix build pass; e2e: the green E2E run of `fc03458`.)
- [ ] 6.3 Manual: try Text mode and the empty-box order on a vault with real notes, desktop and phone
