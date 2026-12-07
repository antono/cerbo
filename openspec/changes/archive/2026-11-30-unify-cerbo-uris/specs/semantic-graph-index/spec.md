## MODIFIED Requirements

### Requirement: Index follows page create, write and delete

When a page is created, written or deleted through Cerbo, the system SHALL replace that object's triples in the index. It SHALL NOT change any other object's triples, and SHALL NOT write any other object's files.

#### Scenario: New link appears in the index
- **WHEN** page A is saved with a new `cerbo:///<uuid-b>` link
- **THEN** a query for pages linking to B SHALL return A without a manual reindex
- **THEN** no file of object B SHALL be modified

#### Scenario: Removed annotation leaves the index
- **WHEN** a page is saved without an annotation it previously had
- **THEN** the index SHALL no longer contain that annotation

#### Scenario: Link to a page created later
- **WHEN** page A links to `cerbo:///<uuid-c>` before C exists, and C is created later with that UUID
- **THEN** after C is created the index SHALL contain `A schema:citation C`


### Requirement: Index contains every live object's graph

For every live object, the index SHALL contain the triples of its `meta.ttl` and `annotations.ttl`, with every `cerbo:///` IRI resolved to the vault (`cerbo://<vault>/…`), and one `schema:citation` triple from the object to each object its `page.md` links to with `cerbo:///<uuid>` or `cerbo://<vault>/<uuid>`, whether or not the target exists. Each object's triples SHALL live in the named graph whose name is the object's own IRI. Ontology objects SHALL be included. Trashed objects SHALL NOT appear in the index.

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

#### Scenario: Trashed object is absent
- **WHEN** an object is moved to the trash
- **THEN** none of its triples SHALL remain in the index, including its outgoing links
