# hybrid-search Specification

## Purpose

One search that finds pages both by their exact words and by meaning, so neither the person nor an agent has to guess which search fits a query.

## Requirements

### Requirement: Merge word and meaning rankings

Hybrid search SHALL rank pages by merging the word ranking and the meaning ranking with reciprocal rank fusion: a page SHALL be ranked by the sum over both rankings of `1 / (60 + rank)`. Its order SHALL depend only on ranks, not on raw scores.

#### Scenario: Exact name found
- **WHEN** a page titled "Widget 137" exists and the query is "Widget 137"
- **THEN** hybrid search SHALL return it first

#### Scenario: Description found
- **WHEN** a page about a kitchen scale never uses the words "weighing flour for bread"
- **THEN** hybrid search for "weighing flour for bread" SHALL still return it, with `matched` holding `meaning`

### Requirement: Hybrid hit score and matched rankings

The `score` of a hybrid hit SHALL be its reciprocal rank fusion sum divided by the best sum possible with the rankings used (`2 / 61` with both, `1 / 61` with words alone), so it is between 0 and 1 and the best possible hit scores 1. Each hit SHALL list in `matched` the rankings that found it (`words`, `meaning`).

#### Scenario: Both agree
- **WHEN** a page is the best hit of both rankings
- **THEN** it SHALL be first in hybrid search, with `matched` holding `words` and `meaning`
- **THEN** its `score` SHALL be 1

#### Scenario: Score of a hit
- **WHEN** a page is ranked 1st by words and 3rd by meaning
- **THEN** its `score` SHALL be `(1/61 + 1/63) / (2/61)`, about 0.984

### Requirement: Hybrid falls back to words

When the vault has no embeddings, or the model cannot be loaded, hybrid search SHALL return the word ranking alone and SHALL say so: a `note` field in MCP and JSON output, a line on stderr in the CLI. It SHALL NOT fail.

#### Scenario: Vault without embeddings
- **WHEN** a vault has no embeddings and an agent calls `search_hybrid`
- **THEN** it SHALL return word hits, each with `matched: ["words"]`
- **THEN** the result SHALL carry a note that embeddings are off and `cerbo index --embeddings` turns them on

### Requirement: Filters and memories before the limit

Hybrid search SHALL apply the `type` and `annotated` filters and leave out agent memories before taking `limit` hits, so it returns `limit` hits whenever that many pages pass.

#### Scenario: Filtered hybrid search
- **WHEN** 137 pages match "city" and 20 of them carry `schema:Place`
- **AND** hybrid search asks for 10 with `annotated: "schema:Place"`
- **THEN** 10 hits SHALL be returned, all carrying `schema:Place`

### Requirement: MCP search_hybrid tool

The vault's MCP server SHALL offer `search_hybrid` with `query`, `limit` (default 10), `type` and `annotated`, returning `{uuid, title, score, matched, section?, snippet?}`. The `usage` guide SHALL name it as the default search, and SHALL keep `search_text` for literal strings and `search_semantic` for pure meaning.

#### Scenario: Agent default search
- **WHEN** an agent reads the `usage` guide
- **THEN** it SHALL be told to use `search_hybrid` first

#### Scenario: Tool result fields
- **WHEN** an agent calls `search_hybrid` with `query: "Berlin"`
- **THEN** every hit SHALL have `uuid`, `title`, `score` and `matched`
