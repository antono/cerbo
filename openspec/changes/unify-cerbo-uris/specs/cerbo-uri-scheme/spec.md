## ADDED Requirements

### Requirement: URI authority names a vault or the system
A `cerbo:` URI SHALL have the form `cerbo://<authority>/<path>`, where `<authority>` is a vault UUID, the word `system`, or empty. No other authority SHALL be valid.

#### Scenario: Object IRI
- **WHEN** object `O` of vault `V` is named outside the vault's files (graph, SPARQL results, MCP, CLI output)
- **THEN** its IRI SHALL be `cerbo://V/O`

#### Scenario: Cerbo vocabulary
- **WHEN** the `cerbo:` prefix is expanded
- **THEN** it SHALL expand to `cerbo://system/ontology/`

#### Scenario: Guide resources
- **WHEN** the MCP server lists its guide resources
- **THEN** their URIs SHALL be `cerbo://system/guide/<topic>`

#### Scenario: Old forms are not objects
- **WHEN** a page contains `cerbo://O` or `cerbo://objects/O`
- **THEN** neither SHALL be treated as a link to object `O`

### Requirement: Vault files use the empty authority for their own vault
Files inside a vault (`page.md`, `meta.ttl`, `annotations.ttl`, the prefix map) SHALL name objects of the same vault as `cerbo:///<object>` and SHALL NOT contain the vault's own UUID in a `cerbo:` URI. Reading SHALL resolve an empty authority to the vault being read.

#### Scenario: Link in a page
- **WHEN** a page of vault `V` contains `[B](cerbo:///B)`
- **THEN** the graph SHALL contain `<cerbo://V/A> schema:citation <cerbo://V/B>`

#### Scenario: Writing normalises own-vault IRIs
- **WHEN** a page of vault `V` is saved with `[B](cerbo://V/B)`
- **THEN** the stored `page.md` SHALL contain `[B](cerbo:///B)`

#### Scenario: Another vault's IRI is kept
- **WHEN** a page of vault `V` is saved with `[X](cerbo://W/X)` and `W` ≠ `V`
- **THEN** the stored `page.md` SHALL contain `cerbo://W/X` unchanged

#### Scenario: Copied vault stays consistent
- **WHEN** the files of vault `V` are copied into a new vault `W` (with a new `vault.toml` id)
- **THEN** every link in `W` SHALL resolve to objects of `W`

### Requirement: Graph names
Each object's named graph SHALL be the object's own absolute IRI. The similarity graph SHALL be `cerbo://<vault>/graphs/similarity`.

#### Scenario: Query one object's graph
- **WHEN** `SELECT ?t FROM <cerbo://V/A> WHERE { ?p schema:name ?t }` runs
- **THEN** it SHALL return the title of `A` only
