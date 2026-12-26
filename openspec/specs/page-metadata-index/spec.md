# Page Metadata Index

## Purpose

Defines requirements for the `cerbo index` CLI command, which rebuilds `annotations.ttl` by re-parsing page content, rebuilds the semantic index and removes leftover `backrefs.ttl` files. Supports scoped operation across all vaults, a single vault, or a single page.

## Requirements

### Requirement: Index page metadata with scope control

The system SHALL provide a CLI command `cerbo index` that regenerates `annotations.ttl` files by re-parsing page content and updates the semantic index, with support for three scopes: all pages (default), single vault, or single page. `--vault` takes a registered vault ID or a vault path. It SHALL NOT write `backrefs.ttl` files.

#### Scenario: Index all pages across all vaults
- **WHEN** user runs `cerbo index` with no arguments
- **THEN** system scans all registered vaults and the vault around the current directory, processes all pages, and regenerates annotations and the semantic index for each page

#### Scenario: Index specific vault by ID or path
- **WHEN** user runs `cerbo index --vault <id-or-path>`
- **THEN** system processes only pages within the specified vault

#### Scenario: Index single page by UUID
- **WHEN** user runs `cerbo index --page <page-uuid>`
- **THEN** system processes only the specified page, updating its outgoing links and annotations

#### Scenario: Conflicting scope flags
- **WHEN** user runs `cerbo index --vault <vault-uuid> --page <page-uuid>`
- **THEN** system exits with error: "Cannot specify both --vault and --page"

#### Scenario: Handle parsing errors gracefully
- **WHEN** a page.md file is corrupted or unparseable
- **THEN** system logs the error, continues processing remaining pages, and exits with non-zero status code

### Requirement: Extract and regenerate annotation metadata

The system SHALL parse each `page.md` file for `[text]{prefix:Type}` annotations and regenerate the `annotations.ttl` file for that page. Ontology objects are not indexed this way.

#### Scenario: Page with annotations
- **WHEN** page contains `[John Doe]{foaf:Person}` and `[ACME Corp]{schema:Organization}`
- **THEN** system writes `annotations.ttl` with both annotations, including line/column positions

#### Scenario: Page with no annotations
- **WHEN** page contains no annotation syntax
- **THEN** `annotations.ttl` is rewritten with no annotations

### Requirement: Provide progress feedback

The system SHALL display progress information during indexing operations for user feedback.

#### Scenario: Progress updates
- **WHEN** indexing a vault with 500 pages
- **THEN** system displays periodic updates like "Processing 100/500 pages..." to stderr

#### Scenario: Summary on completion
- **WHEN** indexing completes
- **THEN** system outputs summary statistics to stdout: total pages processed, links found, annotations extracted, errors encountered

#### Scenario: Error reporting
- **WHEN** errors occur during indexing
- **THEN** system logs error details (file path, error message) to stderr and exits with non-zero code

### Requirement: Idempotent operation

The system SHALL produce identical results when run multiple times on the same vault state.

#### Scenario: Multiple runs on all pages
- **WHEN** user runs `cerbo index` twice on unchanged vault
- **THEN** second run produces identical annotations.ttl files and an index answering every query identically

#### Scenario: Multiple runs on single page
- **WHEN** user runs `cerbo index --page <uuid>` twice without changing the page
- **THEN** second run produces identical annotations.ttl and index content as first run

#### Scenario: Incremental changes
- **WHEN** user adds a link to page A, runs index, then removes the link and runs index again
- **THEN** final state matches original state (the target page no longer lists A as a backlink)

### Requirement: Backfill missing slugs

The system SHALL detect objects that have a `page.md`, are not ontologies and whose `meta.ttl` lacks a `cerbo:slug` predicate, and write a derived slug back to `meta.ttl`, computed from the title (`schema:name`) using the project slug algorithm (kebab-case ASCII, deunicode-transliterated, lowercase, 1..=80 characters, fallback to `untitled-<first-8-chars-of-uuid>` for empty results). The system SHALL emit one log line per backfilled object to stderr. A `--no-backfill-slug` flag SHALL disable this behavior, making `cerbo index` read-only with respect to slugs.

#### Scenario: Backfill a missing slug
- **WHEN** a note has the title "Rust Ownership" and no `cerbo:slug`
- **AND** `cerbo index` is run without `--no-backfill-slug`
- **THEN** `meta.ttl` is updated to include `cerbo:slug "rust-ownership"`
- **THEN** stderr logs a line identifying the UUID and the new slug

#### Scenario: Do not backfill when flag is set
- **WHEN** an object has no `cerbo:slug`
- **AND** `cerbo index` is run with `--no-backfill-slug`
- **THEN** `meta.ttl` SHALL NOT be modified
- **THEN** stderr logs that the slug is missing (so users can fix it manually)

#### Scenario: Skip when slug already present
- **WHEN** an object already has `cerbo:slug "custom-name"`
- **AND** `cerbo index` is run
- **THEN** `meta.ttl` SHALL NOT be modified for that object's slug

#### Scenario: Backfill skips ontology objects
- **WHEN** an object is an Ontology
- **AND** `cerbo index` is run
- **THEN** `meta.ttl` for the ontology SHALL NOT receive a `cerbo:slug` (ontologies are not symlinked)

### Requirement: Validate virtualPath shape

The system SHALL validate `cerbo:virtualPath` on every Note object. Invalid values SHALL be reported to stderr with the offending UUID and the specific reason. The system SHALL NOT auto-fix invalid `cerbo:virtualPath` values; the user must repair them by editing `meta.ttl` directly.

#### Scenario: Detect leading slash
- **WHEN** an object's `cerbo:virtualPath` begins with `/`
- **THEN** stderr reports the UUID and the reason "virtualPath must not begin with `/`"
- **THEN** `meta.ttl` SHALL NOT be modified

#### Scenario: Detect `..` segment
- **WHEN** an object's `cerbo:virtualPath` contains a `..` segment
- **THEN** stderr reports the UUID and the reason "virtualPath must not contain `..` segments"
- **THEN** `meta.ttl` SHALL NOT be modified

#### Scenario: Detect empty segment
- **WHEN** an object's `cerbo:virtualPath` contains an empty segment (e.g. `notes//rust`)
- **THEN** stderr reports the UUID and the reason "virtualPath must not contain empty segments"
- **THEN** `meta.ttl` SHALL NOT be modified

#### Scenario: Valid virtualPath passes
- **WHEN** an object's `cerbo:virtualPath` is `notes/rust`
- **THEN** validation produces no error for that object

### Requirement: Detect combined-path collisions

The system SHALL compute the rendered path `<virtualPath>/<slug>` for every non-ontology object and detect collisions of two kinds: (a) two or more objects producing the same combined path (leaf-vs-leaf), and (b) one object's combined path coinciding with another object's `cerbo:virtualPath` segment at the same level (dir-vs-leaf). Collisions SHALL be reported to stderr with the offending paths and UUIDs. The system SHALL exit non-zero if any collisions are detected.

#### Scenario: Leaf-vs-leaf collision
- **WHEN** two objects produce the combined path `notes/rust/ownership`
- **THEN** stderr reports the colliding path and both UUIDs
- **THEN** the command exits non-zero

#### Scenario: Dir-vs-leaf collision
- **WHEN** object A has combined path `notes/rust` and object B has combined path `notes/rust/ownership`
- **THEN** stderr reports that `notes/rust` would have to be both a symlink and a directory
- **THEN** stderr reports both UUIDs
- **THEN** the command exits non-zero

#### Scenario: No collision
- **WHEN** no two objects' combined paths collide
- **THEN** the collision check exits with status zero (subject to other index errors)

### Requirement: Rebuild the semantic graph index

`cerbo index` SHALL rebuild the semantic graph index after regenerating annotations, using the same scope: all vaults, `--vault`, or `--page`. With `--page`, only that page's triples SHALL be replaced in the index. With `--page --embeddings`, embeddings are still refreshed for every changed page of that vault.

#### Scenario: Default run rebuilds the graph
- **WHEN** the user runs `cerbo index`
- **THEN** every vault's semantic index SHALL match its files afterwards

#### Scenario: Single page
- **WHEN** the user runs `cerbo index --page <uuid>`
- **THEN** only that page's triples SHALL be replaced in the index

### Requirement: Remove legacy backrefs files

A full `cerbo index` of a vault SHALL delete every `backrefs.ttl` file of live objects in that vault and report how many it deleted. Cerbo SHALL ignore `backrefs.ttl` files everywhere else, and SHALL NOT read backlinks from them.

#### Scenario: Upgrading an existing vault
- **WHEN** a vault still contains 137 `backrefs.ttl` files and the user runs `cerbo index`
- **THEN** no `backrefs.ttl` SHALL remain under `vault/`
- **THEN** the summary SHALL report 137 removed legacy files

#### Scenario: Leftover file is ignored
- **WHEN** an object still has a `backrefs.ttl` that names a page which no longer links to it
- **THEN** that page SHALL NOT be listed as a backlink

### Requirement: Refresh embeddings on request

`cerbo index --embeddings` SHALL compute embeddings for every page in scope whose content changed since its last embedding, then refresh the `cerbo:similarTo` links. Unchanged pages SHALL NOT be re-embedded.

#### Scenario: Only changed pages are embedded
- **WHEN** the user runs `cerbo index --embeddings` twice and edits one page in between
- **THEN** the second run SHALL compute exactly one embedding

### Requirement: Summary includes semantic index statistics

The completion summary of `cerbo index` SHALL include the number of triples in the index, the number of legacy `backrefs.ttl` files removed and, when `--embeddings` is given, the number of pages embedded. With `--json`, these SHALL be the fields `triples`, `legacy_backrefs_removed` and `embedded`.

#### Scenario: JSON summary
- **WHEN** the user runs `cerbo index --embeddings --json`
- **THEN** the JSON summary SHALL contain numeric `triples`, `legacy_backrefs_removed` and `embedded` fields
