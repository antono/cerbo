# Ontology Management

## Purpose
Define how ontologies (Schema.org, FOAF, custom) are managed as first-class objects in Cerbo.

## Requirements

### Requirement: Ontology as Object
The system SHALL treat ontologies as first-class objects stored under `.cerbo/objects/<uuid>/` with `type: :Ontology` in `meta.ttl`. Ontology objects SHALL have `page.md` (containing documentation) and MAY have `:original-url` pointing to the ontology source.

#### Scenario: Bundled ontology on init
- **WHEN** user runs `cerbo init`
- **THEN** Schema.org ontology object SHALL be created
- **THEN** FOAF ontology object SHALL be created
- **THEN** both SHALL have `type: :Ontology` in `meta.ttl`

#### Scenario: Import custom ontology
- **WHEN** user runs `cerbo import-ontology <url>`
- **THEN** a new object with `type: :Ontology` SHALL be created
- **THEN** `meta.ttl` SHALL contain `:original-url` with the provided URL
- **THEN** `page.md` SHALL contain the fetched ontology documentation

### Requirement: Prefix Mapping
The system SHALL maintain a per-vault `.cerbo/ontology-map.toml`, a TOML file with one `[prefixes.<prefix>]` table per prefix, mapping each prefix (e.g., "schema", "ex") to a namespace IRI and, optionally, the UUID of the ontology object that documents it. Annotation resolution SHALL read only the map of the vault the page belongs to. The system SHALL use this mapping to resolve `prefix:` in HackMD annotations like `[Text]{schema:Place}` to the namespace IRI followed by the local name.

#### Scenario: Resolve prefix in annotation
- **WHEN** `ontology-map.toml` maps `schema` to namespace `https://schema.org/` and ontology `<uuid-schema-org>`
- **THEN** `[Text]{schema:Place}` SHALL resolve to `<https://schema.org/Place>`
- **THEN** the ontology object `<uuid-schema-org>` SHALL NOT appear in the annotation type IRI

#### Scenario: Map belongs to the vault
- **WHEN** two vaults map the prefix `ex` to different namespaces
- **THEN** annotations in each vault SHALL resolve `ex:` using that vault's own map

#### Scenario: Auto-register imported ontology
- **WHEN** user runs `cerbo import-ontology <url> --prefix ex --namespace https://example.org/vocab#`
- **THEN** `ontology-map.toml` SHALL map `ex` to `https://example.org/vocab#` and the new ontology object's UUID
- **THEN** subsequent `[Text]{ex:Type}` annotations SHALL resolve to `<https://example.org/vocab#Type>`

#### Scenario: Import without a namespace
- **WHEN** user runs `cerbo import-ontology <url>` without `--prefix` and `--namespace`
- **THEN** the ontology object SHALL be created
- **THEN** `ontology-map.toml` SHALL NOT change
- **THEN** a warning SHALL say that annotations cannot use the ontology until it is registered with `--prefix` and `--namespace`

#### Scenario: Only one of the two flags
- **WHEN** user runs `cerbo import-ontology <url> --prefix ex` without `--namespace`
- **THEN** the command SHALL exit non-zero and create no object

#### Scenario: Map is stored as TOML
- **WHEN** `ex` is registered with namespace `https://example.org/vocab#` and ontology `<uuid>`
- **THEN** `ontology-map.toml` SHALL contain a `[prefixes.ex]` table with `namespace = "https://example.org/vocab#"` and `ontology = "<uuid>"`

#### Scenario: Unreadable map
- **WHEN** `ontology-map.toml` is not valid TOML or has a key other than `namespace` and `ontology` in a prefix table
- **THEN** loading the map SHALL fail with an error naming `ontology-map.toml`

### Requirement: Ontology Object Storage
Ontology objects SHALL follow the same storage layout as pages. The `meta.ttl` MUST contain `type: :Ontology`. The `page.md` contains human-readable documentation about the ontology.

#### Scenario: Ontology object structure
- **WHEN** reading an ontology object at `.cerbo/objects/<uuid-ontology>/`
- **THEN** `meta.ttl` SHALL contain `type: :Ontology`
- **THEN** `page.md` SHALL exist with documentation content
- **THEN** `annotations.ttl` MAY exist (if documentation has HackMD annotations)

### Requirement: Well-known prefixes are built in

The prefixes `schema` (`https://schema.org/`), `foaf` (`http://xmlns.com/foaf/0.1/`), `dcterms` (`http://purl.org/dc/terms/`), `skos` (`http://www.w3.org/2004/02/skos/core#`), `rdf`, `rdfs`, `owl` and `xsd` (their W3C namespaces) SHALL resolve without any map entry. A vault map entry for the same prefix SHALL take precedence.

#### Scenario: Fresh vault resolves schema
- **WHEN** a vault's `ontology-map.toml` is empty
- **THEN** `[Berlin]{schema:Place}` SHALL resolve to `<https://schema.org/Place>`

#### Scenario: Vault overrides a built-in prefix
- **WHEN** the vault maps `schema` to `https://example.org/schema/`
- **THEN** `[Berlin]{schema:Place}` SHALL resolve to `<https://example.org/schema/Place>`

### Requirement: Vault-owned vocabulary namespace
A vocabulary created in a vault SHALL use the hash namespace of its ontology object: `cerbo:///<ontology-uuid>#` in the vault's files, `cerbo://<vault>/<ontology-uuid>#` in the graph.

#### Scenario: Create a vocabulary
- **WHEN** a vault-owned vocabulary with prefix `my` is created as object `T` in vault `V`
- **THEN** the prefix map SHALL map `my` to `cerbo:///T#`
- **THEN** `[Pie]{my:Recipe}` SHALL index as type `<cerbo://V/T#Recipe>`
