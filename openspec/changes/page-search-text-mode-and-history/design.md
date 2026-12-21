# Design

## Context

`GlobalSearch.svelte` (`Ctrl+P`) has two modes. **Objects** filters
`app.pages`, `app.vaultObjects` and `app.views` by a title substring in
`search-results.ts`, with no ranking. **Commands** is entered with the `>`
prefix or a button (`command-mode.ts`), and recently run commands come first,
kept in memory only.

The hybrid search (`core::semantic::hybrid::search`, change `improve-search`)
returns `HybridHit { uuid, title, score, matched, section, snippet }` and a
`note` when only words were used. The desktop and Android apps run core in
process. `src-tauri/src/semantic.rs` already serialises index work behind
`IndexGate` and drops stale "similar notes" requests with a ticket
(`Superseded`). Per-device vault state already lives in the vault's cache
folder (`<cache>/<vault id>/git-journal.toml`).

## Goals / Non-Goals

**Goals:**
- Objects mode stays instant: no backend call per key, and its ranking is
  computed in the frontend from lists the app already holds.
- Text mode finds pages by what they say, keeps up with typing and never
  blocks or downloads.
- The empty box opens on what this person reaches for from search on this
  device.

**Non-Goals:**
- Changing `cerbo search` or the MCP search tools.
- Syncing history across devices (the user chose local).
- Fuzzy (typo-tolerant) title matching and keyboard-layout correction
  (`ыуфкср` → `search`); these are possible follow-ups.
- Recording opens made outside the search box (the user chose search opens
  only).

## Decisions

### D1. Three modes, chosen by prefix or button
The modes are Objects (no prefix), Commands (`>`) and Text (`?`).
`command-mode.ts` grows a `searchMode(query)` returning
`'objects' | 'commands' | 'text'`, and `withSearchMode(query, mode)` swaps
the prefix and keeps the text. The mode bar gets a third button, "Text".
The footer hint shows `?` for text next to `>` for commands.
*Why a mode, not one merged list:* the user's choice. It keeps Objects mode
instant and predictable, and Text mode can take its time.
*Prefix `?`:* free in the box today and easy to type; it can be changed
before implementation.

### D2. Ranking title hits (`search-results.ts`)
The match is normalised by lower-casing and folding `ё`→`е`, on the title and
the query alike. Each hit gets a tier: 0 for the whole title, 1 for the
title's start, 2 for a word start (after a space or punctuation), 3 for
anywhere. Hits sort by tier, then history rank (D4, passed in as a
`Map<uuid, number>`), then pages before other objects, then title. Pure and
covered by vitest. The limit stays at 15. All objects are scanned: a vault of
137 to a few thousand titles sorts well under a frame.

### D3. Text mode wiring
- **Command:** `search_text_hybrid(query, limit)` in `src-tauri/src/semantic.rs`.
  It takes a ticket like `similar_get`, holds `IndexGate` and returns
  `Superseded` when a newer search has started. It runs
  `core_semantic::hybrid::search` with `refresh_embeddings: false`.
- **No download:** the embedder is built only when the model is already in
  the cache (`model::cached_model_dir`). Otherwise the search runs words only,
  and core's `note` explains why. *Why:* typing in a search box must never
  start a download of about 100 MB on a phone.
- **Frontend:** a 150 ms debounce, then one call. Each call gets an
  increasing id, and an answer whose id is not the latest is ignored
  (`Superseded` is silent). Hits stay on screen while the next query runs,
  with a small spinner in the input.
- **Hit row:** title; the `section` heading in muted text; the `snippet`
  below, with the query's words in bold using the same normalisation. No
  scores are shown.
- **Empty Text query** (`?` alone): shows the search history (D4) as in the
  empty Objects box, filtered to pages.

### D4. Search history (`core/src/search_history.rs`)
- File `<cache>/<vault id>/search-history.toml`:
  ```toml
  [objects.<uuid>]
  visits = [1766300000, 1766213600]   # unix seconds, newest first, ≤ 10
  ```
- `record(path, uuid, now)` adds a visit, trims the object to 10 visits and
  the file to 200 objects (dropping the lowest rank), then writes a temp file
  and renames it.
- `ranked(path, now) -> Vec<(uuid, rank, last)>` applies the frecency weights
  from the spec: 100 within 4 days, 70 within 14, 50 within 31, 30 within 90,
  10 older. It sums over the visits, sorts by rank then by last visit, and
  takes `now` as an argument so tests are deterministic.
- `clear(path)` removes the file.
- Bad TOML counts as empty, and the next `record` replaces the file.
- **Tauri commands:** `search_history_read` (ranked list),
  `search_history_record(uuid)` (fire-and-forget from the frontend; errors
  are logged) and `search_history_clear`. On Android the cache folder is the
  app's own, so the code is the same.
- **Frontend:** `search-history.ts` loads the ranked list when the box opens
  (one small file read) and passes `Map<uuid, rank>` into the ranking. After
  a record it updates the map in memory.

### D5. Clear search history
A new action in the registry (`actions.ts`), "Clear search history", with no
hotkey. It is listed in command mode and calls `search_history_clear`.

## Risks / Trade-offs

- **Hybrid latency on a phone.** An embedding per query can take ~100 ms or
  more on a Pixel. The debounce, the ticket and showing the old hits while
  the new search runs keep typing smooth. If it is still slow, Text mode can
  run words first and add meaning hits when they arrive (not in this
  change).
- **The cache folder may be cleared** by the system or the user, and the
  history goes with it. It is a convenience, so that is acceptable.
- **`?` prefix** collides with a title that starts with `?`. Such a title can
  still be found by typing it without the `?`.
- **The index catches up on the first Text search** after the vault changed.
  This is the same cost as "similar notes", serialised by `IndexGate`.
