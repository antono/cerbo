# Design

## Context

For the motivation, see `proposal.md` (Why). These facts about today's code
shape the design:

- `core/src/semantic/embed.rs::passage_text` embeds
  `passage: <title>\n<raw page.md>`, capped at 32 KiB of characters. The
  model (`intfloat/multilingual-e5-small`, 384 dimensions, pinned in
  `model.rs`) reads only its first 512 tokens.
- `FlatVectors` (`vectors.rs`) holds one unit vector per page UUID and
  answers `top_k` by brute force. That is fine at vault sizes of 10²–10⁴
  pages.
- `SemanticIndex::nearest` (`similarity.rs`) already widens the candidate
  set until the graph filters let through `limit` hits (design D8 of the
  original change). The daemon then drops memories in
  `ops::without_memories`, *after* the limit, which is the short-result bug.
- `SIMILARITY_MIN_SCORE = 0.80` together with `SIMILARITY_NEIGHBOURS = 5`
  builds `cerbo:similarTo`. With E5, nearly every pair is above 0.80.
- `ops::search_text` lowercases every page and does a `find` on each one at
  every call: one substring, no index.
- Pages, the graph and the vectors are kept current through
  `SemanticIndex::catch_up` and the fingerprint table, all under the index
  lock. A new derived index fits into the same loop.

## Goals / Non-Goals

**Goals:**

- Better ranking with the *same* model, from what is embedded and how it is
  combined.
- A search that works with no model at all, including on Android.
- A number to compare later changes against: the quality check.

**Non-Goals:**

- Changing the embedding model. That is a follow-up, decided by the quality
  check.
- An approximate nearest-neighbour index (HNSW). Brute force is still fast
  enough at these sizes.
- A cross-encoder reranker. It needs another model download and roughly
  10× the CPU per query, and is not justified before the quality check.
- The desktop search box and Similar panel UI.

## Decisions

### D1 Passage built from the parsed page, not raw markdown

A new `passage::build(page) -> Passage { header, sections }` walks the page
with `pulldown-cmark`, which `core` already depends on:

- It keeps text, link text and code text.
- It drops link targets, image URLs and HTML.
- For each annotation `[words]{p:T}`, it keeps `words`.

The header is:

```
<title>
Type: <label of rdf:type>. About: <labels of annotation types, unique, in order>.
```

A label is the type's `rdfs:label` in the vault ontology. When there is
none, it is the local name split at case changes (`KitchenScale` →
"Kitchen scale"). Labels come from the graph the index already holds, so
building a passage needs no extra file reads.

The content hash becomes
`sha256(PASSAGE_FORMAT || header || sections...)`, replacing
`content_hash(title, body)`. A type change, an ontology label change, or a
change to the builder (through `PASSAGE_FORMAT`) re-embeds exactly the pages
it affects.

Implementation notes (`core/src/semantic/passage.rs`):

- The plain note class `schema:NoteDigitalDocument`, which every page has,
  is left out of `Type:`. A part with no labels is left out, and a page with
  neither part has no header line, so a plain page embeds as
  `passage: <title>\n<text>`.
- Bare URLs in running text (`https://…`, `cerbo:///…`) and the text of
  autolinks are dropped too. Image alt text is kept.
- An annotation type with an unknown prefix (`cerbo:unresolvedType`) is
  labelled from the `prefix:Type` the person wrote.
- Of several `rdfs:label`s, an untagged one wins, then English, then any.
- The walk returns blocks (headings with their level, paragraphs, items,
  code), which D2 splits into sections.

*Alternative:* embed the raw markdown and add the type to the title only.
That is cheaper, but URLs and `{p:T}` markup would still take part of the
512-token budget.

### D2 Sections: split at headings, best section wins

The text is split at headings into sections of at most ~1,600 characters
(about 400 E5 tokens for mixed Russian and English, which leaves room for
the header). A section that is too long is split again at paragraph ends;
short neighbouring sections are merged. Each embedded section is
`passage: <title> › <heading path>\n<header line 2>\n<section text>`.

Vectors are stored under `<uuid>#<n>`. Under the bare `<uuid>` key, the
store also keeps the page vector: the normalised mean of the section
vectors. `similar` and `cerbo:similarTo` stay page-to-page and use it.
Search ranks sections, folds the ranking into pages by their best section
(max), and reports that section's heading as `section`.

Implementation notes (`passage::sections`, `vectors::PageVectors`):

- A page whose text fits in 1,600 characters (`SECTION_CHAR_LIMIT`) stays
  one section without a heading path, its headings kept as lines of the
  text, so short pages embed exactly as after D1. Only a longer page is
  split, and then a heading goes into the path, not the text.
- A paragraph longer than the limit is cut after the last sentence end in
  the second half of the window, else at a space, else at the limit.
- A section under 400 characters (`SECTION_MIN_CHARS`) merges into the
  previous section, or else the next, when both fit in the limit. A heading
  the merged path loses becomes a line of the text; a heading without text
  that the next section's path names is dropped.
- Every page stores its sections and its mean, even a page of one section,
  so search ranks only section vectors and `similar` only page vectors.
- A merged section remembers the heading path of every part whose text
  it holds (`Section::named`), and its `section` lists them joined with
  `; ` (`Day 2; Day 3`), so a match in a merged short section still names
  its own heading. A merge also keeps, as lines of the text, every heading
  of the short section's path below the part it shares with its new path
  (a dropped empty parent heading included).
- Only the first `PASSAGE_CHAR_LIMIT` (32,768) characters of a page's text
  are split into sections, as before D2 a page embedded at most that much:
  a pasted log or code block costs a few dozen model calls, not thousands.
  The word index holds the whole text.
- `section` is the heading path joined with ` › ` (for example
  `2026-03-14 › Bike`), so a journal's day headings stay apart. A page of
  one section, or the part before a page's first heading, has none. The
  paths are kept per page in `state.json` (`section_headings`), next to the
  content hashes, and carried over by a rebuild with the vectors.
- A format bump keeps the vault opted in to embeddings: the new generation
  gets an empty vector file of the old width, and the next refresh embeds
  every page again.

*Alternatives:*

- Sum or mean of section scores. This rewards long pages, which is exactly
  the journal-page noise described in the proposal.
- Late chunking. It needs a long-context model, which we don't have.

### D3 Own BM25 index instead of tantivy

The new module `core/src/semantic/lexical/` works like this:

- **Tokenizer:** `unicode-segmentation` words → NFKC lowercase → `ё`→`е`.
  Words in Cyrillic go to the Snowball Russian stemmer and words in Latin
  letters to the Snowball English stemmer (`rust-stemmers`). The script
  decides the language, so no language detection is needed. Short stop-word
  lists are used for both languages.
- **Fields:** `title` (weight 3), `about` (annotation words and type labels,
  weight 2) and `text` (weight 1). Scoring is BM25F with k1 = 1.2 and
  b = 0.75.
- **Storage:** postings and document lengths go in one versioned binary file
  next to the vectors (`lexical-<generation>.bin`). It is updated
  incrementally from the same `catch_up` that updates the graph, under the
  same lock.
- **Exact phrases:** a quoted query goes through the word index first to
  find the candidates, then each candidate is checked by substring on its
  stored text. This keeps today's exact-match behaviour.

Implementation notes (`core/src/semantic/lexical/`):

- **Modules.** `tokenize.rs` (terms), `mod.rs` (`LexicalIndex`: BM25F,
  the file format) and `words.rs` (the index of an open `SemanticIndex`,
  word search, snippets). Public API: `semantic::search_words(vault_ctx,
  query, &SearchOptions, IndexOptions) -> Vec<WordHit {uuid, title, score,
  snippet}>`, and on an open index `word_ranking(query)` (every page and
  memory holding a word, best first, no filter), which hybrid search (D4)
  merges, and `search_words(query, &options)`.
- **Tokenizer.** UAX #29 words, NFKC, lowercase, `ё`→`е`. A word with a
  digit is kept whole (`esp32`, `2026`). A word whose letters are all
  Cyrillic goes to the Russian stemmer, all Latin (ASCII and Latin-1/Extended)
  to the English one; mixed or other scripts stay unstemmed. Stop words
  (64 English, 71 Russian) are dropped. `USB-C` is two words, `usb` and `c`.
- **Fields.** `title` is the page's `schema:name`; `about` is the words of
  every `[words]{p:T}` plus the labels of the page's types and annotation
  types (the same labels as the D1 header, so `schema:NoteDigitalDocument`
  is left out); `text` is the D1 visible text. BM25F: per term,
  `tf̃ = Σ w_f·tf_f / (1 − b + b·len_f/avg_f)` and
  `idf = ln(1 + (N − df + 0.5)/(df + 0.5))`, score `Σ idf·tf̃/(k1 + tf̃)`;
  ties by UUID, so the ranking does not depend on indexing order.
- **What is indexed.** Every live object with a `page.md`, memories
  included (D5); the filters, the memory filter among them, run through the
  same filter-and-widen loop as `nearest` (`filtered`), before the limit.
- **File.** `lexical-<generation>.bin`: magic `CERBOLEX`, a file version
  (`FILE_VERSION`, bumped also when the tokenizer changes), a term
  dictionary, then per page its field lengths and term counts. Postings are
  rebuilt on load. A missing, damaged or other-version file is built again
  from the graph and the pages; it is not an error. `remove_other_generations`
  removes old `lexical-*` files.
- **When it changes.** `catch_up` and the save path (`update_objects`,
  `catch_up_paths`) update the changed pages after the graph took them and
  before the fingerprints are saved, so a failed word update is retried by
  the next catch-up. A change to an ontology object (a vocabulary file) may
  relabel any page's types, so it indexes every page again. A full rebuild
  builds the word index after it switches to the new graph (a failure there
  is a warning; the next operation builds it). Opening an index whose
  generation has no word file builds one (indexes written before this
  change). The file is read only when an operation needs words or has
  changes to apply.
- **Quoted queries.** A query wholly in double quotes checks every indexed
  page's title and `page.md` by case-insensitive substring, as
  `search_text` did, and ranks the matches by the BM25F score of the
  phrase's words, then title matches first, then by title. This deviates
  from "the word index finds the candidates": link targets are not in the
  index, so a quoted `cerbo:///…` link could not be found through it.
- **Snippets.** About 120 characters of the visible text around the stretch
  of 80 characters holding the most distinct query terms (the earliest of
  equals), cut at word boundaries; the opening of the text when only the
  title or `about` matched. A quoted hit's snippet comes from the raw
  `page.md`, so a matched link target is shown.
- **`search_text`.** `ops::search_text` now takes the index guard and calls
  `search_words` with the memory filter. Its MCP description, the usage guide
  line and the man page's MCP paragraph describe the ranking and quotes.

*Why not tantivy:* it brings a large dependency tree, its own directory
format and a writer thread model, and it is more build surface on Android.
What we need is about 500 lines. A vault of 10⁴ pages fits in a few MB of
postings. If vaults outgrow this, the module's interface (`index`,
`remove`, `search(query, k)`) can be backed by tantivy later.

### D4 Reciprocal rank fusion, k = 60

`hybrid::search`:

1. Take the top `N = max(50, 5·limit)` pages from each ranking.
2. Score each page as Σ `1/(60 + rank)`.
3. Sort, breaking ties by the word rank.
4. Run the result through the same filter and widen loop as `nearest`.

RRF needs no score calibration between BM25 and cosine. That matters here,
because E5 cosine scores are not comparable across queries. The returned
`score` is the fused score divided by the best possible (`2/61`), so it is
in 0–1. The guide says it only compares hits of one query.

*Alternative:* a weighted sum of normalised scores. It needs per-query
min/max normalisation and a tuned weight, and it is easy to overfit to one
vault.

Implementation notes (`core/src/semantic/hybrid.rs`):

1. **Filters before each ranking's depth.** Each ranking runs through the
   filter-and-widen loop (`filtered`, the memory filter among the patterns)
   with `limit = N` first, and the two filtered lists are fused; the fused
   list is cut at `limit`. This is step 4 moved before step 1: ranks are
   counted among the pages that pass, so a filter that only the lowest
   pages of both rankings pass (spec "Filtered hybrid search") still fills
   `limit`, which a fixed top `N` filtered afterwards would not.
2. **API.** `semantic::hybrid::search(vault_ctx, text, &SearchOptions,
   embedder, IndexOptions) -> HybridResults {hits, note?}`, and
   `SemanticIndex::search_hybrid` on an open index. A hit is `HybridHit
   {uuid, title, score, matched, section?, snippet?}`; `matched` is a list
   of `Ranking` (`words`, `meaning`), words first. `section` comes from the
   meaning ranking, `snippet` from the word ranking (a meaning-only hit has
   none). `RRF_K`, `RRF_MIN_DEPTH`, `RRF_DEPTH_FACTOR` and `depth(limit)`
   are public.
3. **Ties** go to the better word rank, then the better meaning rank, then
   the UUID, so the order never depends on hashing.
4. **Score.** The fused score divided by the best possible with the
   rankings used: `2/61` with both, `1/61` in the fallback, so the top word
   hit of a fallback scores 1.0 and not 0.5.
5. **Fallback.** `NoEmbeddings` gives the note `NOTE_NO_EMBEDDINGS` (it
   names `cerbo index --embeddings`); `ModelUnavailable` (from loading the
   model, refreshing stale pages or embedding the query) gives a note with
   the model error. Nothing is embedded in a vault without embeddings. Any
   other error is still an error.
6. **Quotes.** A query in double quotes takes the literal path for words
   (as `search_text`) and its unquoted text for meaning. An empty query, or
   empty quotes, finds nothing in core and is an error in the daemon.
7. **Refresh.** Like `search`, hybrid search re-embeds stale pages first
   unless `IndexOptions.refresh_embeddings` is false
   (`SemanticIndex::meaning_vectors`, shared with `search` and `similar`).

First run of `search_quality` with hybrid (the task 9.1 record may
replace this): words MRR 0.815, meaning 0.886, hybrid 0.892 (recall@5
0.819 / 0.875 / 0.903). Hybrid lifts "soldering iron powered over USB-C"
(meaning 6, words 1 → 2), which raises `cross` MRR from 0.549 to 0.604; "весы, чтобы
взвесить муку" is still missed by all three, and "измерить ток зарядки
телефона" drops out of the top 10 (meaning had it at 10).

### D5 Filtering moves into core and covers memories

`SearchOptions` gets `exclude_memories: bool`, which defaults to true. It
adds `FILTER NOT EXISTS { ?page a cerbo:AgentMemory }` to the patterns that
`nearest`, the word search and hybrid already run before the limit.
`ops::without_memories` is removed from the search paths.

Memories stay embedded and in the word index, because memory recall may use
them later.

Implementation notes (`SemanticIndex::filter_patterns`, `ops::index_status`):

1. The filter is one more line in `filter_patterns`, so `nearest` (similar)
   and `nearest_sections` (search) both apply it inside the filter-and-widen
   loop. The CLI and the desktop get it through `SearchOptions::default()`;
   the daemon sets it explicitly.
2. `index_status` (task 4.2) reports `built`, `usable`, `generation`,
   `pages`, `embeddedPages`, `embeddedMemories`, `stalePages`, `graphStale`
   (the old meaning of `stale`: the graph needs a rebuild), `stale`
   (`graphStale` or `stalePages > 0`) and `wordIndex` (`current`, `stale`
   or `missing`). It takes the index guard and catches the graph up
   incrementally (never when the graph is stale, so it never rebuilds),
   then `SemanticIndex::embedding_status` compares each page's passage hash
   with the stored one; it embeds nothing. In a vault without embeddings
   no page is stale. Pages come from the index, not `page_list`, so
   `pages` and `embeddedPages` count the same set.
3. `wordIndex` looks for `IndexLocation::lexical_path(generation)`
   (`lexical-<generation>.bin`). Until task 6.2 writes that file it is
   always `missing`; 6.2 should keep the name or update `index_status`.

### D6 Calibrated similarity threshold

At each refresh that changes vectors, the index takes up to 2,000 random
page pairs with a fixed seed and records the mean μ and standard deviation
σ of their cosine scores in the index state. A `cerbo:similarTo` link needs
a score ≥ μ + 3σ, and each page keeps at most `SIMILARITY_NEIGHBOURS`
links. Vaults with fewer than 20 pages get no links, because the statistics
mean nothing there.

`similar` itself is unchanged: it ranks and is not thresholded.

Implementation notes (`similarity::SimilarityStats`, `SemanticIndex::similarity_plan`):

1. **Statistics live with the links.** `IndexState.similarity_stats`
   (`pages`, `pairs`, `mean`, `std_dev`; omitted when `None`) holds the
   statistics the current links were made with. A vault with at most 2,000
   pairs uses every pair; a larger one samples 2,000 pairs (SplitMix64, seed
   137) over the page vectors sorted by UUID. Memories count as pages here,
   as they did for links before.
2. **Relink only when the threshold moves.** Every refresh that changes
   vectors samples new statistics. They replace the stored ones, and every
   link is made again, only when the threshold moves by more than 0.01, the
   vault crosses 20 pages, or no statistics are stored yet. Otherwise the
   links are updated around the changed pages with the stored statistics,
   so all links always share one threshold and a one-page edit in a large
   vault does not recompute every link.
3. **σ = 0.** The threshold is also kept strictly above μ, so a vault whose
   pairs all score alike gets no links.
4. **Rebuilds.** A rebuild that carries the links over keeps their
   statistics; one that recomputes the links from the carried vectors takes
   new statistics (`link_all`).
5. **Tests.** The core tests give their vaults 20 background pages of words
   found nowhere else (`Vault::background`, which avoids the mock embedder's
   hash collisions), so the old link tests keep their meaning. The new test
   `clustered_vault_links_only_within_clusters` is the spec scenario: three
   topics of three pages among 20 other topics, unrelated pairs at 0.80 and
   pairs on one topic at 0.90; the threshold lands at about 0.85.

### D7 MCP surface

- `search_hybrid` joins `search_text` and `search_semantic`. It stays in the
  existing `search_*` family; search is not an object verb, which the
  naming spec already accepts.
- All three tools take `type` and `annotated`, both optional strings.
- `search_text` gets `score`. Its literal matching moves behind quotes (see
  the `full-text-search` spec).
- `Call::SearchHybrid` goes in `core/src/rpc/mod.rs`, and
  `ops::search_hybrid` runs on the `EmbedWorker`. When there are no
  embeddings, or the model fails to load, it falls back to the word ranking
  with a `note`.
- The `usage` guide says: `search_hybrid` first, `search_text` with quotes
  for literal strings, and `search_semantic` when you only want meaning.
  Agilo's tool list and the permission map in `sessions/permission.rs` get
  the new tool.

Implementation notes (`Call::SearchHybrid`, `ops::search_hybrid`, MCP):

1. **RPC.** `Call::SearchHybrid {vault, query, limit, types, annotated}`
   (method `search_hybrid`), and `SearchText` gets `types` and `annotated`
   (both `serde(default)`, like `SearchSemantic`). The RPC fields are lists,
   as on `SearchSemantic` and `Similar`; the MCP tools take one string each
   (`type`, `annotated`), passed as a one-element list.
2. **Result shape.** `search_hybrid` returns an object `{hits, note?}`, not
   a list, so the fallback note travels with the hits; `search_text` and
   `search_semantic` still return lists. The session feed's result count
   (`sessions/mod.rs`) reads `hits` too, and `is_cerbo_search` knows
   `search_hybrid`.
3. **Daemon.** `ops::search_hybrid` rejects an empty query (as
   `search_text`), takes the index guard and runs the whole search on the
   `EmbedWorker`; the worker's model is loaded only when something is
   embedded, so a vault without embeddings never loads it.
4. **Agilo and permissions.** Agilo takes its tool list from the MCP
   server, and `sessions/permission.rs` decides by permission mode, not by
   tool, so neither has a list to extend: the new tool reaches Agilo
   through the server, and the permission test lists it among the tools
   `auto` allows.
5. **Docs.** The `usage` guide starts "Find things" with `search_hybrid`,
   keeps `search_text` (quoted) for literal strings and `search_semantic`
   for meaning only, and names the filters; the server summary
   (`guide::SUMMARY`) says the same; the `cerbo-mcp-usage` skill is
   regenerated. The man page's MCP paragraph lists `search_hybrid` and the
   filters; the `cerbo search --mode` part is task 8.1.

CLI notes (task 8.1, `cerbo search --mode`, `cli/src/main.rs`):

1. **Modes.** `--mode hybrid|meaning|words` (clap value enum, default
   `hybrid`). Through a running daemon they map to `Call::SearchHybrid`,
   `SearchSemantic` and `SearchText`; without one, to
   `semantic::hybrid::search`, `semantic::search` and
   `semantic::search_words`. `words` never builds an embedder.
2. **The note and `--json`.** The JSON spec says stdout is only an array
   of hits, and the hybrid spec puts the fallback note "on stderr in the
   CLI". So `--json` prints only `hits` (the RPC answer's `{hits, note?}`
   is unpacked) and the note is always a `Note: ...` line on stderr, with
   or without `--json`. The exit status stays 0.
3. **Plain output.** Still one line per hit, `<score>  <uuid>: <title>`,
   with ` › <section>` appended when the hit has a section. Snippets and
   `matched` appear only in `--json`, so the line format scripts read
   stays the same.
4. **Empty text.** The CLI rejects an empty text, or empty double quotes,
   in every mode before it opens the index, with the daemon's message
   ("the search text is empty"); the core hybrid search would otherwise
   return nothing without saying why.
5. **Docs.** Besides the man page (search, similar, SEMANTIC SEARCH), the
   `cerbo-cli` skill, `docs/cli.md` and `README.md` now describe the modes.
   The repo's own docs vault pages were not changed (they must be edited
   through the CLI).

### D8 Quality check

The fixture vault lives in `core/tests/fixtures/search-eval/`: about 40
pages in Russian and English, including thin device pages, long mixed
journal pages and near-duplicates. `queries.toml` holds about 30 queries,
each with the expected page UUIDs.

`core/tests/search_quality.rs` is `#[ignore]`. It needs `ORT_DYLIB_PATH`
and the real model. It prints recall@5 and MRR for `words`, `meaning` and
`hybrid`, and it asserts that hybrid has the best MRR of the three. The
first run's numbers go into this design as the baseline.

Each page of the fixture is a Markdown file in `pages/` with a TOML header
(`uuid`, `title`, an optional extra `type`). The test writes them into a
temporary vault as `meta.ttl`, `page.md` and `annotations.ttl`. Every
query has a `kind`: `name` (an exact name), `form` (another word form),
`describe` (a description without the page's words), `cross` (query and
page in different languages), `deep` (the answer is in the last section of
a long journal page) and `near` (one of two near-duplicates is right). The
fixture has 40 pages and 36 queries.

**Baseline** (2026-12-21, code before this change, `multilingual-e5-small`).
`words` is today's `search_text`: one lowercased substring, title matches
first. `meaning` is today's `cerbo search`. Hybrid does not exist yet.

| mode | recall@5 | MRR |
|---|---|---|
| words | 0.306 | 0.292 |
| meaning | 0.917 | 0.832 |
| hybrid | n/a | n/a |

MRR per kind:

| kind (queries) | words | meaning |
|---|---|---|
| name (11) | 0.818 | 1.000 |
| form (3) | 0.167 | 1.000 |
| describe (9) | 0.000 | 0.907 |
| cross (6) | 0.000 | 0.535 |
| deep (4) | 0.250 | 0.521 |
| near (3) | 0.000 | 0.833 |

What it shows: the substring search finds only exact names and fails on
any query of more than one word that is not a literal phrase. Meaning is
weakest on cross-language queries about thin pages ("soldering iron powered
over USB-C" finds the Russian Pinecil page at rank 10, and "весы, чтобы
взвесить муку" finds the kitchen scale at rank 9) and on `deep` queries,
where the answer sits beyond the 512-token window of a journal page
(ranks 2–4). These are the cases D1 and D2 target. On a fixture this
small, meaning is already strong, so hybrid has to beat an MRR of 0.832.

**After D1** (cleaner passages, one vector per page; same model):

| mode | recall@5 | MRR |
|---|---|---|
| meaning | 0.875 | 0.855 |

MRR rises for `cross` (0.552), `deep` (0.583) and `near` (1.000); `describe`
is 0.903. Recall@5 falls by one query: "весы, чтобы взвесить муку" drops
from rank 9 to past rank 10, while the Pinecil query rises from rank 10 to 6.

**After D2** (sections of at most 1,600 characters, best section wins):

| mode | recall@5 | MRR |
|---|---|---|
| meaning | 0.875 | 0.886 |

`deep` rises from 0.583 to 0.875 (all four queries in the top 2; three at
rank 1). `describe` is 0.900 and `cross` 0.549. The kitchen-scale query is
still past rank 10: its page is short, so sections do not touch it.

**After D3** (the word index; `words` is now `search_text`'s BM25F search):

| mode | recall@5 | MRR |
|---|---|---|
| words | 0.819 | 0.815 |
| meaning | 0.875 | 0.886 |

Words by kind: `name` 1.000, `form` 0.667 (Snowball stems "Булгаков" to
`булгак` but the page's "Булгакова" to `булгаков`), `describe` 0.889, `cross` 0.333, `deep` 0.833, `near`
1.000. Words find "soldering iron powered over USB-C" at rank 1 (meaning:
6), so the two rankings fail on different queries, which is what hybrid
search (D4) needs. Neither finds "весы, чтобы взвесить муку" yet.

**After D4–D7** (hybrid search; sections of at most 1,600 characters, RRF
k = 60, depth N = max(50, 5 × limit); task 9.1, 2026-12-21):

| mode | recall@5 | MRR | baseline recall@5 | baseline MRR |
|---|---|---|---|---|
| words | 0.819 | 0.815 | 0.306 | 0.292 |
| meaning | 0.875 | 0.886 | 0.917 | 0.832 |
| hybrid | 0.903 | 0.892 | n/a | n/a |

MRR per kind:

| kind (queries) | words | meaning | hybrid |
|---|---|---|---|
| name (11) | 1.000 | 1.000 | 1.000 |
| form (3) | 0.667 | 1.000 | 1.000 |
| describe (9) | 0.889 | 0.900 | 0.889 |
| cross (6) | 0.333 | 0.549 | 0.604 |
| deep (4) | 0.833 | 0.875 | 0.875 |
| near (3) | 1.000 | 1.000 | 1.000 |

Hybrid has the best MRR and recall@5 of the three, so the section size and
N stay as they are (open questions closed without tuning). The gain comes
from `cross`: "soldering iron powered over USB-C" rises from rank 6
(meaning) to 2. Hybrid loses one `describe` query, "измерить ток зарядки
телефона", which meaning finds only at rank 10 and words not at all; it
falls out of the top 10. "весы, чтобы взвесить муку" is still not found by
any mode. The margin over meaning is small (0.006) on a fixture where
meaning is already strong; the check on a vault with real notes (task 9.2)
and the model benchmark follow-up are where larger differences should show.

## Risks / Trade-offs

- **Every page is embedded again after the upgrade.** That is about 1 s per
  100 pages on a desktop machine, and slower on a phone. → It happens once, on first
  use, with the existing progress output.
- **Stemming conflates words** (Snowball over-stemming in Russian). → Hybrid
  softens it, and quoted search gives exact matches.
- **Mixed-script words** (`USB-C`, `ESP32`) are segmented differently. →
  Tokens that hold digits are indexed unstemmed, as a whole.
- **RRF throws away confidence:** a clear single winner and a flat field
  look alike. → `matched` and the per-ranking ranks are kept for the guide's
  advice, and the quality check watches for it.
- **More vectors per page** (sections). → At 384 floats per section, 10⁴
  sections are about 15 MB, and brute force over that is still in the
  millisecond range.
- **Changed `cerbo search` default and `search_text` order** may surprise
  scripts. → Both are marked BREAKING in the proposal, and `--mode meaning`
  restores the old `cerbo search`.

## Migration Plan

- `FORMAT_VERSION` 2 → 3. An old cache is discarded and rebuilt on first
  open, as on earlier format bumps. Embeddings stay opt-in: a vault without
  them gets only the word index.
- Rollback: an older Cerbo sees format 3, discards the cache and rebuilds
  its own. No vault file changes at any point.

## Open Questions

- The exact section size (D2) and the RRF depth `N` (D4) are tuned from the
  first quality-check run. Neither changes the specs. Settled in task 9.1:
  hybrid already beats both single modes with 1,600 characters and
  N = max(50, 5 × limit), so both stay.
