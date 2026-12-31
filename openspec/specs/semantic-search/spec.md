# semantic-search Specification

## Purpose
Finds notes by meaning rather than exact words, using text embeddings computed locally, and exposes the resulting similarity as implicit links in the vault's graph index.

## Requirements

### Requirement: Embeddings are computed locally

The system SHALL compute page embeddings on the user's machine. Page text SHALL NOT be sent over the network. The only network access SHALL be the one-time download of the embedding model.

#### Scenario: Offline after model download
- **WHEN** the model has been downloaded and the machine is offline
- **THEN** `cerbo index --embeddings`, `cerbo search` (in every mode) and `cerbo similar` SHALL work

### Requirement: Model is downloaded on first use

The first command that needs the embedding model SHALL download it into the user's cache directory, reporting progress on stderr. Later commands SHALL reuse the cached model.

#### Scenario: First use
- **WHEN** the user runs `cerbo index --embeddings` and the model is not cached
- **THEN** the model SHALL be downloaded with progress on stderr
- **THEN** indexing SHALL continue after the download

#### Scenario: Download impossible
- **WHEN** the model is not cached and cannot be downloaded
- **AND** the user runs a command that cannot do without it (`cerbo index --embeddings`, `cerbo search --mode meaning` or `cerbo similar`)
- **THEN** the command SHALL exit non-zero with a message saying the embedding model is unavailable

#### Scenario: Hybrid search without the model
- **WHEN** the model cannot be loaded and the user runs `cerbo search "trip"`
- **THEN** the command SHALL return the word matches and say on stderr that the model is unavailable

### Requirement: Model files are pinned and verified

Each Cerbo release SHALL name one exact revision of the embedding model and the SHA-256 checksum of every model file. A downloaded or cached file whose checksum differs SHALL NOT be used: the system SHALL delete it and report the model as unavailable with an error naming the file.

#### Scenario: Tampered download
- **WHEN** a downloaded model file does not match its pinned checksum
- **THEN** the file SHALL be deleted
- **THEN** a command that cannot do without the model SHALL exit non-zero and name the file and the checksum mismatch
- **THEN** a hybrid search SHALL return word matches and name the file in its note

#### Scenario: Same model on every machine
- **WHEN** two machines run the same Cerbo release and download the model
- **THEN** both SHALL use byte-identical model files

### Requirement: Model can be provided without a download

When the environment variable `CERBO_MODEL_DIR` is set, the system SHALL load the model files from that directory, verify them against the pinned checksums, and SHALL NOT access the network for the model.

#### Scenario: Pre-provisioned model
- **WHEN** `CERBO_MODEL_DIR` points to a directory with the pinned model files and the machine is offline
- **THEN** `cerbo index --embeddings` SHALL work without any download

#### Scenario: Wrong files in the directory
- **WHEN** `CERBO_MODEL_DIR` points to files that do not match the pinned checksums
- **THEN** the system SHALL name the mismatching file (failing the command, or in the note of a hybrid search) and SHALL NOT fall back to a download

### Requirement: Embeddings are opt-in per vault

A vault SHALL have no embeddings until `cerbo index --embeddings` runs on it. Until then, `cerbo search --mode meaning` and `cerbo similar` SHALL exit non-zero and tell the user to run `cerbo index --embeddings`; `cerbo search` in its default `hybrid` mode SHALL rank by words alone and say so on stderr. `--mode words` needs no embeddings.

#### Scenario: Search before embeddings exist
- **WHEN** the user runs `cerbo search "trip"` in a vault without embeddings
- **THEN** the command SHALL exit zero with the word matches and a note on stderr saying why

#### Scenario: Search by meaning before embeddings exist
- **WHEN** the user runs `cerbo search "trip" --mode meaning` in a vault without embeddings
- **THEN** the command SHALL exit non-zero and suggest `cerbo index --embeddings`

### Requirement: Saving a page does not compute embeddings

Saving a page SHALL NOT compute its embedding. Instead, `cerbo search` (in `hybrid` and `meaning` mode) and `cerbo similar` SHALL first refresh the embeddings of pages whose content changed since their last embedding, so results always reflect saved content.

#### Scenario: Fresh note is found
- **WHEN** the user saves a new page about Berlin and immediately runs `cerbo search "Berlin"`
- **THEN** the new page SHALL be considered in the results

### Requirement: Search pages by meaning

`cerbo search <text>` SHALL return pages for `<text>`, best first, in the mode given by `--mode`: `hybrid` (the default, see the `hybrid-search` capability), `meaning` (closest in meaning only) or `words` (the word index only, see `full-text-search`). Each result SHALL show the page UUID, title and a score. `--limit <n>` SHALL bound the number of results, and SHALL default to 10.

#### Scenario: Synonym match
- **WHEN** a page titled "Trip to Berlin" exists and the user runs `cerbo search "vacation in Germany" --mode meaning`
- **THEN** that page SHALL appear in the results

#### Scenario: Result limit
- **WHEN** the user runs `cerbo search "notes" --limit 3`
- **THEN** at most 3 results SHALL be returned

#### Scenario: Default mode is hybrid
- **WHEN** the user runs `cerbo search "Widget 137"` without `--mode`
- **THEN** the results SHALL be the hybrid ranking

### Requirement: Search works across Russian and English

Search SHALL match meaning across Russian and English, so a query in one language can find a page written in the other.

#### Scenario: Russian query, English page
- **WHEN** a page titled "Trip to Berlin" exists and the user runs `cerbo search "поездка в Берлин"`
- **THEN** that page SHALL appear in the results

### Requirement: Find similar pages

`cerbo similar <uuid>` SHALL return the pages closest in meaning to the given page, best first, excluding the page itself. It SHALL accept `--limit <n>`, defaulting to 10. An unknown UUID SHALL produce a non-zero exit.

#### Scenario: Similar pages exclude the source
- **WHEN** the user runs `cerbo similar <uuid>`
- **THEN** the page `<uuid>` SHALL NOT appear in the results

#### Scenario: Unknown page
- **WHEN** the user runs `cerbo similar 00000000-0000-0000-0000-000000000000`
- **THEN** the command SHALL exit non-zero with "Object not found"

### Requirement: Results can be filtered through the graph

`cerbo search` and `cerbo similar` SHALL accept `--type <prefix:Class>` to keep only objects with that `rdf:type` (for example `schema:WebPage`), and `--annotated <prefix:Type>` to keep only pages carrying an annotation of that type. Filters SHALL apply before `--limit`, in every mode. The MCP search tools SHALL accept the same filters as `type` and `annotated`.

#### Scenario: Filter by annotation
- **WHEN** the user runs `cerbo search "city" --annotated schema:Place`
- **THEN** every result SHALL be a page containing a `schema:Place` annotation

#### Scenario: Filters do not shrink the result count
- **WHEN** 137 pages match the query and 20 of them carry `schema:Place`
- **AND** the user runs `cerbo search "city" --annotated schema:Place --limit 10`
- **THEN** 10 results SHALL be returned, all carrying `schema:Place`

#### Scenario: Filter through MCP
- **WHEN** an agent calls `search_semantic` with `annotated: "ex:KitchenScale"`
- **THEN** every hit SHALL carry an `ex:KitchenScale` annotation

### Requirement: JSON output for search commands

With `--json`, `cerbo search` and `cerbo similar` SHALL print only a JSON array on stdout, of objects with the fields `uuid`, `title` and `score`. A hit found through a section SHALL also have `section`, the heading of that section. A `hybrid` hit SHALL also have `matched`, the list of rankings that found it (`words`, `meaning`). A hit found by the word ranking (`words` mode, and a `hybrid` hit whose `matched` holds `words`) SHALL also have `snippet`, about a line of the page's text around the match.

#### Scenario: Search as JSON
- **WHEN** the user runs `cerbo search "trip" --json`
- **THEN** stdout SHALL be a valid JSON array whose items have `uuid`, `title` and `score`

#### Scenario: Word hits carry a snippet
- **WHEN** the user runs `cerbo search "flour" --mode words --json`
- **THEN** every item SHALL also have `snippet`

#### Scenario: Similar as JSON
- **WHEN** the user runs `cerbo similar <uuid> --json`
- **THEN** stdout SHALL be a valid JSON array whose items have `uuid`, `title` and `score`

### Requirement: Implicit similarity links in the index

After embeddings are refreshed, the index SHALL link each page to at most 5 of its closest pages with `cerbo:similarTo`, together with the similarity score, so SPARQL can query them. A link SHALL be made only when its score stands out from the vault's usual score between unrelated pages, measured from the vault's own vectors, not a fixed score. A vault with fewer than 20 embedded pages SHALL get no links, because its usual score cannot be measured from so few pages. These links SHALL exist only in the index and SHALL NOT be written to vault files.

#### Scenario: Similar pages queryable by SPARQL
- **WHEN** a vault holds at least 20 embedded pages, two of them about Berlin and the rest about unrelated topics
- **THEN** `cerbo sparql 'SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }'` SHALL return the Berlin pair

#### Scenario: Small vault has no links
- **WHEN** a vault holds 5 embedded pages, two of them about Berlin
- **THEN** `cerbo sparql 'SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }'` SHALL return no rows
- **THEN** `cerbo similar` SHALL still rank the other Berlin page first

#### Scenario: Unrelated pages are not linked
- **WHEN** a vault holds pages about Berlin, sourdough and keyboards, and every pair scores between 0.80 and 0.83
- **THEN** no `cerbo:similarTo` link SHALL join a Berlin page to a sourdough page

#### Scenario: Vault files untouched
- **WHEN** similarity links are computed
- **THEN** no file in the vault SHALL contain `cerbo:similarTo`

### Requirement: What is embedded for a page

The text embedded for a page SHALL be its title, the label of its type, the labels of the types its annotations carry, and its markdown text. In that text, a link SHALL keep its visible words and drop its target, and an annotation `[words]{prefix:Type}` SHALL keep its words. A page SHALL be embedded again when this text changes, for example when its type changes.

#### Scenario: Type label makes a short page findable
- **WHEN** a page "Widget 137" holds only `[Widget 137]{ex:KitchenScale}` and a URL, and the vault labels `ex:KitchenScale` "Kitchen scale"
- **THEN** `cerbo search "weighing ingredients" --mode meaning` SHALL rank it above a page whose text mentions no weighing

#### Scenario: Link targets are not embedded
- **WHEN** a page's text is `See [Berlin](cerbo:///<uuid>)`
- **THEN** the embedded text SHALL contain "See Berlin" and SHALL NOT contain `cerbo:///`

#### Scenario: Type change re-embeds
- **WHEN** a page's type changes and its text does not
- **THEN** the next refresh SHALL embed that page again

### Requirement: Long pages are embedded in sections

A page whose embedded text is longer than the model reads at once SHALL be embedded as several sections, split at headings first and at paragraph ends when a section is still too long. Each section SHALL carry the page title and its heading. A page SHALL score as its best section, and SHALL appear at most once in a result list.

#### Scenario: Text past the model window is found
- **WHEN** a page has 20 sections and only the last one is about sourdough
- **THEN** `cerbo search "sourdough" --mode meaning` SHALL return that page
- **THEN** its hit SHALL name the matching section's heading in `section`

#### Scenario: Short sections merged
- **WHEN** a page has 20 short sections `Day 1` … `Day 20`, merged into fewer embedded sections, and only `Day 3` is about sourdough
- **THEN** the `section` of its hit for "sourdough" SHALL name `Day 3` among the headings of the merged section (`Day 1; Day 2; Day 3; …`)

#### Scenario: One hit per page
- **WHEN** three sections of the same page match a query
- **THEN** the page SHALL appear once in the results

### Requirement: Memories never take a result slot

Agent memories SHALL be left out of `search`, `similar` and the daemon's search calls before the result limit is applied, so leaving them out never shortens the result list.

#### Scenario: Limit filled despite a matching memory
- **WHEN** a memory's text matches a query best, and at least 5 pages match it too
- **AND** the search asks for 5 results
- **THEN** 5 pages SHALL be returned and none of them SHALL be the memory

### Requirement: Index status counts what it says

The MCP tool `index_status` SHALL report `pages` and `embeddedPages` over the same set (pages, not memories), `embeddedMemories` apart, `stalePages` (pages whose embedded text changed since their last embedding), and whether the word index is up to date. `stale` SHALL be true while `stalePages` is above zero.

#### Scenario: Memories counted apart
- **WHEN** a vault has 137 pages and 6 memories, all embedded
- **THEN** `index_status` SHALL report `pages: 137`, `embeddedPages: 137` and `embeddedMemories: 6`

#### Scenario: New page not yet embedded
- **WHEN** a page is created after the last embedding refresh
- **THEN** `index_status` SHALL report `stalePages: 1` and `stale: true`
