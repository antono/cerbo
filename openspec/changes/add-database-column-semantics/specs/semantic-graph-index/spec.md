# Spec Delta

## MODIFIED Requirements

### Requirement: Index contains every live object's graph

For every live object, the index SHALL contain the triples of its `meta.ttl`, `annotations.ttl` and `ontology.ttl`, with every `cerbo:///` IRI resolved to the vault (`cerbo://<vault>/…`), and one `schema:citation` triple from the object to each object its `page.md` links to with `cerbo:///<uuid>` or `cerbo://<vault>/<uuid>`, whether or not the target exists. For a database it SHALL also contain the triples of its rows and table shapes described in the database semantics spec. Each object's triples SHALL live in the named graph whose name is the object's own IRI. Ontology objects SHALL be included. Trashed objects SHALL NOT appear in the index.

#### Scenario: Object metadata is queryable
- **WHEN** an object's `meta.ttl` states `schema:name "Index"`
- **THEN** the index SHALL contain that triple with the object's `cerbo://<vault>/<uuid>` IRI as subject

#### Scenario: Outgoing link is queryable
- **WHEN** page A's `page.md` contains `[B](cerbo:///<uuid-b>)` and B exists
- **THEN** the index SHALL contain `<cerbo://<vault>/<uuid-a>> schema:citation <cerbo://<vault>/<uuid-b>>`

#### Scenario: Broken link is queryable
- **WHEN** page A links to a UUID that is not a live object
- **THEN** the index SHALL contain the `schema:citation` triple
- **THEN** the index SHALL contain no triple with that UUID's IRI as subject, so the link can be found as broken

#### Scenario: Annotation is queryable
- **WHEN** a page contains `[Berlin]{schema:Place}` and has been indexed
- **THEN** the index SHALL contain that page's annotation triples

#### Scenario: Vocabulary is queryable
- **WHEN** a vault-owned vocabulary `T` declares class `Recipe` in its `ontology.ttl`
- **THEN** the index SHALL contain `<cerbo://<vault>/T#Recipe> rdf:type rdfs:Class` in the graph of `T`

#### Scenario: Vocabulary edited behind Cerbo's back
- **WHEN** an ontology's `ontology.ttl` is changed by git or a text editor
- **THEN** the next query SHALL see the changed vocabulary

#### Scenario: Trashed object is absent
- **WHEN** an object is moved to the trash
- **THEN** none of its triples SHALL remain in the index, including its outgoing links

#### Scenario: Database rows are queryable
- **WHEN** database D has a table with two rows
- **THEN** the named graph `cerbo://<vault>/D` SHALL contain both rows and the table's shape

## ADDED Requirements

### Requirement: Index follows database changes

When a database's `schema.toml` or any of its `tables/*.csv` is written through Cerbo, or changed outside Cerbo and found by the catch-up step, the system SHALL replace that database's triples in the index, as it does for a page.

#### Scenario: Row added in the app
- **WHEN** the person adds a row to a table and then runs a SPARQL query for the table's rows
- **THEN** the new row is in the answer

#### Scenario: Table changed by git sync
- **WHEN** sync brings a new version of `tables/Hardware.csv` and an agent then queries the graph
- **THEN** the answer reflects the new file
