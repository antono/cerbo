# Proposal

## Why

The search box (`Ctrl+P`) finds objects only by a substring of their title,
in the order the vault lists them. The vault now has a word index and a
hybrid (words + meaning) search, but the box cannot reach a page by what it
says. When the box opens empty it lists pages in vault order, so the page
someone opens every day sits wherever the tree puts it.

## What Changes

- The search box gets a third mode, **Text**, beside **Objects** and
  **Commands**. It searches the pages' text with the hybrid search
  (`core::semantic::hybrid`). Each hit shows its title, the section it was
  found in and a snippet. The `?` prefix switches to it, the way `>` switches
  to commands, and so does a button for touch screens.
- Text mode runs while the person types: one search at a time, the newest
  query wins, and older answers are dropped. Without embeddings it falls back
  to the word index and says so in one line. It never downloads the model.
- Objects mode ranks title matches by how well they match: the whole title,
  then the start of the title, then the start of a word, then anywhere.
  Within each of these, objects opened from search more often and more
  recently come first. Case and `ё`/`е` are ignored.
- **Search history:** every object opened from the search box (either mode)
  is recorded on this device. When the box opens empty, those objects come
  first, ranked by frecency (how often × how recently). Everything else
  follows as today.
- The history is per vault and per device. It lives in the vault's cache
  folder as TOML, outside git. A command, "Clear search history", forgets it.
- New desktop/Android commands: `search_text_hybrid`, `search_history_read`,
  `search_history_record`, `search_history_clear`.

## Capabilities

### New Capabilities
- `search-history`: which objects were opened from the search box on this
  device, how they are ranked (frecency), where the record lives and how it
  is cleared.

### Modified Capabilities
- `object-search`: the order of hits (match quality, then search history),
  the empty box listing the search history first, and the new Text mode.

## Impact

- **Frontend:** `src/lib/GlobalSearch.svelte`, `src/lib/search-results.ts`
  (ranking), `src/lib/command-mode.ts` (a third prefix and mode), a new
  `src/lib/search-history.ts`, and the action registry (Clear search
  history).
- **Desktop/Android backend:** `src-tauri/src/semantic.rs` (hybrid search
  command, behind the same `IndexGate` as similar notes) and a new
  `src-tauri` command module for the history.
- **Core:** a new `core/src/search_history.rs` that reads, records, ranks
  and clears the history (pure, unit-tested). It uses no new dependencies.
- **Tests:** vitest for ranking and modes, Rust unit tests for frecency and
  the history file, and e2e on desktop and phone sizes for both modes and
  for the empty-box order.
- No CLI or MCP change. `cerbo search` keeps its own modes.
