# Tasks

## 1. Quality check first (baseline)

- [x] 1.1 Add the fixture vault `core/tests/fixtures/search-eval/` (about 40 Russian and English pages: thin device pages, long journal pages, near-duplicates) and `queries.toml` (about 30 queries with expected UUIDs). Verify that `cargo test -p cerbo-core fixture_loads` parses it.
- [x] 1.2 Add the ignored `core/tests/search_quality.rs`, which prints recall@5 and MRR per mode. Run it with the real model on today's code and record the baseline in `design.md` D8.

## 2. Passage builder (D1)

- [x] 2.1 Add `semantic/passage.rs`: a pulldown-cmark walk that keeps link, annotation and code text and drops targets and HTML, plus the header with the type and annotation labels (falling back to the split local name). Verify with unit tests for links, annotations, images and the label fallback.
- [x] 2.2 Replace `passage_text` and `content_hash` with the passage hash (`PASSAGE_FORMAT`), and re-embed when the type or a label changes. Verify with a test: changing the type alone re-embeds the page, and a no-op save does not.

## 3. Sections (D2)

- [x] 3.1 Split passages at headings and paragraph ends within the character budget, merging short sections. Verify with unit tests for a 20-section page, one huge paragraph, and a page without headings.
- [x] 3.2 Store the `<uuid>#<n>` section vectors plus the `<uuid>` page mean. Rank sections, fold to pages by max, and return `section`. Verify with a MockEmbedder test that a match in the last section is found once and is named.
- [x] 3.3 Bump `FORMAT_VERSION` to 3. Verify that an old-format cache is rebuilt by the existing format-bump test, updated.

## 4. Filtering in core (D5)

- [x] 4.1 Add `exclude_memories` to `SearchOptions` (default true) as a filter pattern, and remove `without_memories` from `ops::search_semantic` and `ops::similar`. Verify with a cerboid test: with a matching memory, `limit: 5` returns 5 pages.
- [x] 4.2 Fix the `index_status` counts (`embeddedPages` over pages only, `embeddedMemories`, `stalePages`, the word index state). Verify with a cerboid test for a vault with pages and memories and a new page making `stale` true.

## 5. Calibrated similarity links (D6)

- [x] 5.1 Sample pair statistics at refresh, store μ and σ in the state, and link pages at ≥ μ + 3σ (no links below 20 pages). Verify with a MockEmbedder test of a clustered vault: no cross-cluster links, and the within-cluster links stay. Update the semantic-search scenario test.

## 6. Word index (D3)

- [x] 6.1 Add `unicode-segmentation` and `rust-stemmers`, and the tokenizer: script-based Russian and English stemming, `ё`→`е`, stop words, and number-bearing tokens indexed whole. Verify with unit tests for the "анализатора"/"анализатор", "analyzers"/"analyzer" and `ESP32` cases. Run `nix build .#cerbo` to confirm the dependencies build.
- [x] 6.2 Add the BM25F index (title 3, about 2, text 1), stored in `lexical-<generation>.bin` and updated in `catch_up`. Verify with tests: a fresh page is found right after saving, a deleted page disappears, and a rebuild gives the same ranking as incremental updates.
- [x] 6.3 Rewrite `ops::search_text` on the index, with `score` and `snippet` and the quoted-literal path. Verify with cerboid tests for the ranking, "title beats text" and a quoted `cerbo:///` literal.

## 7. Hybrid search (D4, D7)

- [x] 7.1 Add `semantic::hybrid::search` (RRF k = 60, depth N, filter-and-widen, `matched`, normalised `score`, fallback to words with `note`). Verify with core tests: an exact name first, a description found via meaning, and the fallback without embeddings.
- [x] 7.2 Add `Call::SearchHybrid` and the `type`/`annotated` fields on all three search calls, plus `ops::search_hybrid` on the `EmbedWorker`. Verify with an rpc round-trip test and cerboid tests for filters before the limit.
- [x] 7.3 Add the MCP tool `search_hybrid` and the filter parameters on `search_text` and `search_semantic`. Add it to the Agilo tool list and the permission map. Update `guide/usage.md` (hybrid first, quotes for literals) and the `guide.rs` summary and tests. Verify with the MCP tool-list test and the guide render test.

## 8. CLI

- [x] 8.1 Add `cerbo search --mode hybrid|meaning|words` (default hybrid), with `section` and `matched` in `--json` and the fallback note on stderr. Update `cli/man/cerbo.md` (search, similar, the tool list). Verify with `cli/tests/cli_integration.rs` cases for each mode and with `nix build .#cerbo` (man page generation).

## 9. Integration

- [x] 9.1 Re-run `search_quality` and record the numbers next to the baseline. Hybrid MRR must beat both single modes. If it doesn't, tune the section size and N (design open questions) before archiving.
- [ ] 9.2 Run `nix build .#cerbo .#cerbo-desktop` and the full `cargo test` in the devshell. Then rebuild the index of a vault with real notes and check by hand that exact names, Russian word forms and descriptive queries find the expected pages.

## Workflow follow-up

- Archive the change once it is reviewed, released and checked on a vault with real notes.
- Follow-up change: benchmark `multilingual-e5-base` and `bge-m3` with `search_quality`.
