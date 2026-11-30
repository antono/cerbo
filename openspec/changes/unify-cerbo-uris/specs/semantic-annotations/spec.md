## MODIFIED Requirements

### Requirement: Annotation Extraction
The system SHALL extract HackMD annotations from `page.md` when the page is saved (via CLI or editor). Each annotation SHALL be stored as a blank node in `annotations.ttl` that the page `schema:mentions`, with `schema:name` (text), `rdf:type` (resolved type IRI), and `cerbo:position` (`line:column` in `page.md`). A page saved without annotations SHALL leave no annotation triples behind.

#### Scenario: Extract and store annotations
- **WHEN** `page.md` is saved with content `I visited [Berlin]{schema:Place}.`
- **THEN** `annotations.ttl` SHALL be created/updated
- **THEN** it SHALL be equivalent to:
  ```turtle
  <cerbo:///<uuid>> schema:mentions [
      schema:name "Berlin" ;
      rdf:type <https://schema.org/Place> ;
      cerbo:position "1:10"
  ] .
  ```

#### Scenario: Mentions are queryable with schema.org alone
- **WHEN** a page contains `[Berlin]{schema:Place}`
- **THEN** `SELECT ?page ?name WHERE { ?page <https://schema.org/mentions> [ a <https://schema.org/Place> ; <https://schema.org/name> ?name ] }` over its files SHALL return the page and "Berlin"

#### Scenario: Multiple annotations
- **WHEN** `page.md` contains multiple `[Text]{prefix:Type}` annotations
- **THEN** `annotations.ttl` SHALL contain one `schema:mentions` blank node per annotation

#### Scenario: Last annotation removed
- **WHEN** a page that had annotations is saved without any
- **THEN** its `annotations.ttl` SHALL contain no `schema:mentions` triple
