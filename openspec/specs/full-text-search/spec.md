# full-text-search Specification

## Purpose

Finds pages by the words they contain, ranked by relevance, in Russian and English, without the embedding model. It is the search that always works, and one half of hybrid search.

## Requirements

### Requirement: Word index without a model

The index SHALL keep a word index of every page: title, text (with link targets and annotation markup left out, as for embeddings) and annotation names. It SHALL be kept up to date with saved pages like the graph index, SHALL need no embedding model and no network, and SHALL exist in every vault without an opt-in.

#### Scenario: Works without embeddings
- **WHEN** a vault has never run `cerbo index --embeddings`
- **THEN** `cerbo search "berlin" --mode words` SHALL return the pages that contain "Berlin"

#### Scenario: Fresh page is found
- **WHEN** a page about Berlin is saved and a word search runs right after
- **THEN** the new page SHALL be among the results

### Requirement: Word forms match in Russian and English

Words SHALL be compared case-insensitively, after Unicode normalisation and stemming in the word's language, Russian or English, so that different forms of a word match. `ё` SHALL match `е`.

#### Scenario: Russian word form
- **WHEN** a page contains "логического анализатора"
- **THEN** a word search for "логический анализатор" SHALL return it

#### Scenario: English word form
- **WHEN** a page contains "analyzers"
- **THEN** a word search for "analyzer" SHALL return it

### Requirement: Ranking by relevance

Word search hits SHALL be ranked by BM25 over the page fields, with a title match weighing more than a text match. A page SHALL match when it contains any of the query words, and pages containing more of them, or rarer ones, SHALL rank higher. Each hit SHALL carry a `score`; a larger score SHALL mean a better hit within one query.

#### Scenario: Words in any order
- **WHEN** a page contains "analyzer for logic signals"
- **THEN** a word search for "logic analyzer" SHALL return it

#### Scenario: Title beats text
- **WHEN** page A is titled "Sourdough" and page B only mentions sourdough once in its text
- **THEN** a word search for "sourdough" SHALL rank A above B

### Requirement: search_text keeps exact phrases

The MCP tool `search_text` SHALL return the pages ranked by the word index, with `uuid`, `title`, `score` and a `snippet` around the best match. A query in double quotes SHALL match only pages containing that exact text (case-insensitive), as `search_text` did before, for code, URLs and other literal strings.

#### Scenario: Ranked hits
- **WHEN** an agent calls `search_text` with `query: "logic analyzer"`
- **THEN** the hits SHALL be ordered by `score`, best first, each with a `snippet`

#### Scenario: Quoted literal
- **WHEN** an agent calls `search_text` with `query: "\"cerbo:///36f4\""`
- **THEN** only pages containing that exact text SHALL be returned
