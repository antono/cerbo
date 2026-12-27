# Ontology Management

## Purpose
Define how ontologies (Schema.org, FOAF, custom) are managed as first-class objects in Cerbo.

## Requirements

### Requirement: Ontology as Object
The system SHALL treat ontologies as first-class objects with the class `schema:DefinedTermSet` in `meta.ttl` and the vocabulary itself in `ontology.ttl` (see "Ontology Object Storage"). An imported ontology's `meta.ttl` SHALL record the address it was fetched from as `schema:url`. Importing SHALL parse the fetched file as RDF, whatever its format (Turtle, N-Triples, N-Quads, TriG, RDF/XML or JSON-LD), and SHALL store the result as Turtle. A fetched file that is not RDF, or that holds no triples, SHALL be refused, and no object SHALL be created.

#### Scenario: Bundled ontology on init
- **WHEN** user runs `cerbo init NAME`
- **THEN** Schema.org ontology object SHALL be created
- **THEN** FOAF ontology object SHALL be created
- **THEN** both SHALL have the class `schema:DefinedTermSet` in `meta.ttl` and their vocabulary in `ontology.ttl`

#### Scenario: Import custom ontology
- **WHEN** user runs `cerbo import-ontology <url>` for an RDF/XML file
- **THEN** a new Ontology object SHALL be created
- **THEN** `meta.ttl` SHALL contain `schema:url` with the provided URL
- **THEN** `ontology.ttl` SHALL contain the file's triples as Turtle

#### Scenario: Not an RDF file
- **WHEN** user runs `cerbo import-ontology <url>` and the address returns an HTML page
- **THEN** the command SHALL fail with an error saying the file could not be read as RDF
- **THEN** no object SHALL be created and the prefix map SHALL NOT change

### Requirement: Prefix Mapping
The system SHALL maintain a per-vault prefix map in `cerbo.toml` at the vault root, with one `[prefixes.<prefix>]` table per prefix, mapping each prefix (e.g., "schema", "ex") to a namespace IRI and, optionally, the UUID of the ontology object that documents it. Annotation resolution SHALL read only the map of the vault the page belongs to. The system SHALL use this mapping to resolve `prefix:` in HackMD annotations like `[Text]{schema:Place}` to the namespace IRI followed by the local name.

#### Scenario: Resolve prefix in annotation
- **WHEN** `cerbo.toml` maps `schema` to namespace `https://schema.org/` and ontology `<uuid-schema-org>`
- **THEN** `[Text]{schema:Place}` SHALL resolve to `<https://schema.org/Place>`
- **THEN** the ontology object `<uuid-schema-org>` SHALL NOT appear in the annotation type IRI

#### Scenario: Map belongs to the vault
- **WHEN** two vaults map the prefix `ex` to different namespaces
- **THEN** annotations in each vault SHALL resolve `ex:` using that vault's own map

#### Scenario: Auto-register imported ontology
- **WHEN** user runs `cerbo import-ontology <url> --prefix ex --namespace https://example.org/vocab#`
- **THEN** `cerbo.toml` SHALL map `ex` to `https://example.org/vocab#` and the new ontology object's UUID
- **THEN** subsequent `[Text]{ex:Type}` annotations SHALL resolve to `<https://example.org/vocab#Type>`

#### Scenario: Import without a namespace
- **WHEN** user runs `cerbo import-ontology <url>` without `--prefix` and `--namespace`
- **THEN** the ontology object SHALL be created
- **THEN** `cerbo.toml` SHALL NOT change
- **THEN** a warning SHALL say that annotations cannot use the ontology until it is registered with `--prefix` and `--namespace`

#### Scenario: Only one of the two flags
- **WHEN** user runs `cerbo import-ontology <url> --prefix ex` without `--namespace`
- **THEN** the command SHALL exit non-zero and create no object

#### Scenario: Map is stored as TOML
- **WHEN** `ex` is registered with namespace `https://example.org/vocab#` and ontology `<uuid>`
- **THEN** `cerbo.toml` SHALL contain a `[prefixes.ex]` table with `namespace = "https://example.org/vocab#"` and `ontology = "<uuid>"`

#### Scenario: Unreadable map
- **WHEN** `cerbo.toml` is not valid TOML or has a key other than `namespace` and `ontology` in a prefix table
- **THEN** loading the map SHALL fail with an error naming `cerbo.toml`

### Requirement: Ontology Object Storage
An Ontology object SHALL consist of `meta.ttl`, holding only the object's own metadata (class, title, dates, source address, whether the vault owns it), and `ontology.ttl`, holding the vocabulary as Turtle. It SHALL NOT have a `page.md`. Every way of making an ontology (init, import, a vault-owned vocabulary, adding a type, importing a vault) SHALL write declarations to `ontology.ttl`. `ontology.ttl` SHALL be written with its triples in a stable order, so writing the same vocabulary twice gives the same file.

#### Scenario: Ontology object structure
- **WHEN** reading an ontology object's folder
- **THEN** `meta.ttl` SHALL record the class `schema:DefinedTermSet`
- **THEN** `ontology.ttl` SHALL exist
- **THEN** `page.md` SHALL NOT exist

#### Scenario: Adding a type writes the vocabulary file
- **WHEN** a type `Recipe` is added to a vault-owned vocabulary
- **THEN** `ontology.ttl` SHALL declare `Recipe` as `rdfs:Class`
- **THEN** `meta.ttl` SHALL NOT change

### Requirement: Well-known prefixes are built in

The prefixes `schema` (`https://schema.org/`), `foaf` (`http://xmlns.com/foaf/0.1/`), `dcterms` (`http://purl.org/dc/terms/`), `skos` (`http://www.w3.org/2004/02/skos/core#`), `rdf`, `rdfs`, `owl` and `xsd` (their W3C namespaces) SHALL resolve without any map entry. A vault map entry for the same prefix SHALL take precedence.

#### Scenario: Fresh vault resolves schema
- **WHEN** a vault's `cerbo.toml` has no `[prefixes.*]` tables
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

### Requirement: Ontologies of the old shape are moved on open
When a vault is opened (desktop, daemon or CLI), every Ontology object without `ontology.ttl` SHALL be moved to the new shape: vocabulary triples in its `meta.ttl` SHALL move to `ontology.ttl`; otherwise a `page.md` that parses as RDF SHALL become `ontology.ttl`; in both cases the `page.md` SHALL be removed. An object whose `page.md` is not RDF and whose `meta.ttl` declares nothing SHALL be left unchanged, with a warning naming it. `ontology.ttl` SHALL be written before anything is removed.

#### Scenario: Imported ontology of the old shape
- **WHEN** a vault is opened whose Schema.org object has the downloaded Turtle in `page.md`
- **THEN** the object SHALL have `ontology.ttl` with those triples and no `page.md`

#### Scenario: Vault-owned vocabulary of the old shape
- **WHEN** a vault is opened whose vocabulary declares `Recipe` in `meta.ttl`
- **THEN** `ontology.ttl` SHALL declare `Recipe`, `meta.ttl` SHALL no longer declare it, and `page.md` SHALL be gone

#### Scenario: Unreadable old ontology
- **WHEN** an Ontology object's `page.md` is not RDF and its `meta.ttl` declares nothing
- **THEN** the object SHALL be left unchanged
- **THEN** a warning SHALL name the object

### Requirement: Listing an ontology's types
Listing the types of a prefix (`ontology_read`) SHALL return every class and property declared in the ontology object behind it, imported ontologies included, with label, description and parents. Classes are subjects typed `rdfs:Class` or `owl:Class`; properties are subjects typed `rdf:Property`, `owl:ObjectProperty`, `owl:DatatypeProperty` or `owl:AnnotationProperty`. A prefix with no ontology object SHALL return an empty list.

#### Scenario: Imported ontology lists its classes
- **WHEN** an agent lists the types of `foaf` in a vault with the bundled FOAF object
- **THEN** the list SHALL include the class `Person`

#### Scenario: Schema.org domains
- **WHEN** a property declares `schema:domainIncludes` and `schema:rangeIncludes`
- **THEN** its listed domain and range SHALL include those classes, as they would for `rdfs:domain` and `rdfs:range`

#### Scenario: Built-in prefix without an object
- **WHEN** an agent lists the types of `owl` and no object documents it
- **THEN** the list SHALL be empty

### Requirement: Vault-owned ontologies

A vault SHALL be able to own an ontology that it creates itself, in the vault's own namespace, with its own prefix registered in `.cerbo/ontology-map.json`. Types SHALL be addable to such an ontology after it was created, each recorded as a class declaration in the ontology object's `meta.ttl` with a label and optional description and parent. Ontologies that are bundled or imported SHALL NOT accept added types.

#### Scenario: Create and extend
- **WHEN** a vault-owned ontology with prefix `ex` is created and the type `Recipe` is added
- **THEN** `meta.ttl` of that ontology SHALL declare `Recipe` and `[Pancakes]{ex:Recipe}` SHALL resolve to the vault's namespace followed by `Recipe`

#### Scenario: Taken prefix
- **WHEN** an ontology is created with a prefix that the map already uses
- **THEN** the creation SHALL fail and nothing SHALL change

#### Scenario: Imported ontology
- **WHEN** a type is added to an ontology imported from a URL
- **THEN** the addition SHALL be refused
