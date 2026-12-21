# Proposal

## Why

Searching a vault by meaning gives weak results. A short page that names a
product and links to it is outranked by an unrelated page whose title
happens to be close in meaning, and long daily journal pages show up for
every query. On the other hand, a plain word search finds exact names but
not a word in another form ("анализатора" for "анализатор"), and not two
words that are apart. The code confirms what
causes this:

- A page is embedded as `passage: <title>\n<raw markdown>`. The vector is
  spent on `cerbo:///<uuid>` URLs and `{prefix:Type}` markup. The page's
  type and the types it annotates (for example `schema:Product`), which carry exactly
  the meaning people search for, are left out.
- There is one vector per page, and the model reads only the first 512
  tokens. A long page is cut off, and what is left is mixed into one
  "average" vector that sits close to everything.
- Similarity links use a fixed threshold of 0.80. With `multilingual-e5`,
  even unrelated texts score 0.7–0.9, so `cerbo:similarTo` links almost
  everything to everything.
- The daemon drops agent memories after the top-k is taken, so
  `search_semantic` returns fewer hits than `limit` asks for.
- `search_text` matches one exact substring: no word forms, no several
  words in any order, no ranking beyond "title first". It is the only search
  that works without embeddings, which is the case on Android and in a fresh
  vault.
- Nothing combines the two. Exact names win with words, descriptions win
  with meaning, and an agent has to guess which tool to call.

## What Changes

- **Cleaner passages:** the text embedded for a page is its title, its type
  and the labels of the types it annotates, then its text with link targets
  and annotation markup stripped (the visible words stay). When the text
  embedded for a page changes, the page is embedded again.
- **Sections:** a page longer than the model's window is embedded as
  several sections, split at headings. A page scores as its best section,
  and a hit names that section.
- **Word index:** a ranked full-text index (BM25) over titles, text and
  annotation names, with Russian and English stemming. It is kept up to date
  like the graph index and needs no model. It ranks `search_text` hits and
  adds a `score` to them. **BREAKING (output order):** hits are ordered by
  relevance, not "title first, then the page list".
- **Hybrid search:** a new search that merges the word ranking and the
  meaning ranking with reciprocal rank fusion. Each hit says which of the
  two found it. Without embeddings, it falls back to words only and says
  so.
- **Filters before the limit, everywhere:** agent memories and the
  `--type`/`--annotated` filters are applied before `limit`, so a search
  always returns `limit` hits when there are that many. The MCP search
  tools take the `type` and `annotated` filters too.
- **Similarity links that mean something:** `cerbo:similarTo` uses a
  threshold calibrated on the vault's own score spread, not the fixed 0.80.
- **Honest status:** `index_status` counts pages and memories apart, and
  reports the word index and stale embeddings.
- **MCP:** a new `search_hybrid` tool. The guide recommends it as the
  default search, and keeps `search_text` for literal strings and
  `search_semantic` for pure meaning.
- **CLI:** `cerbo search` gets `--mode hybrid|meaning|words`, with hybrid as
  the default (**BREAKING**: `cerbo search` was meaning-only). The man page
  is updated.
- **Quality check:** a fixed Russian and English query set over a fixture
  vault, scored by recall@5 and MRR. It runs as an ignored test with the
  real model, so a later model change (e5-base, bge-m3) can be compared by
  numbers.

## Capabilities

### New Capabilities

- `full-text-search`: the ranked word index (tokenizing, stemming, BM25,
  fields) and the `search_text` contract on top of it.
- `hybrid-search`: merging word and meaning rankings into one result list,
  the fallback without embeddings, and the MCP and CLI entry points.

### Modified Capabilities

- `semantic-search`: what text is embedded per page, sections, filters
  before the limit (memories included), the calibrated similarity
  threshold, the `cerbo search` mode, and the hit fields (`section`).

## Impact

- `core/src/semantic/`: `embed.rs` (passage building), `similarity.rs`
  (sections, filtering, calibrated threshold), `vectors.rs` (section keys),
  the new `lexical/` module (index, tokenizer, BM25), and the new
  `hybrid.rs`.
- `cerboid/src/ops.rs`, `server.rs` and `core/src/rpc/mod.rs`: the new
  `SearchHybrid` call, filters on the search calls, the memory filter moved
  into core, and the `index_status` fields.
- `cerboid/src/mcp/mod.rs` and `guide/usage.md`: the `search_hybrid` tool,
  filter parameters, and the guidance on which search to pick.
- `cli/src/main.rs` and `cli/man/cerbo.md`: `--mode` and the new output
  fields.
- New dependencies: `rust-stemmers` and `unicode-segmentation` (both pure
  Rust, and both build for Android).
- The index cache format version goes up. Existing caches are rebuilt on
  first use, and every page is embedded again once (an embedded passage
  changed).
- Out of scope: the desktop search box (Ctrl+P stays title-only), the
  Similar panel UI, and changing the embedding model.
