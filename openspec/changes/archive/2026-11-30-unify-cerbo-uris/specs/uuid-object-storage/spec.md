## MODIFIED Requirements

### Requirement: Link Format
The system SHALL use `cerbo:///<uuid>` for every link from a `page.md` to an object of the same vault, and `cerbo://<vault>/<uuid>` for an object of another vault. The system SHALL NOT include `/page.md` or `/image.png` suffix. Link type (page vs attachment) is determined by the target object's `meta.ttl` type.

#### Scenario: Page link in markdown
- **WHEN** user creates link to another page of the same vault
- **THEN** the markdown link SHALL be `[Page Title](cerbo:///<uuid>)`
- **THEN** the link SHALL NOT include `/page.md` suffix

#### Scenario: Attachment link in markdown
- **WHEN** user creates link to an attachment of the same vault
- **THEN** the markdown link SHALL be `![Alt Text](cerbo:///<uuid>)`
- **THEN** the link SHALL NOT include the filename

### Requirement: Meta TTL Structure
The system SHALL store object metadata in `meta.ttl` using Turtle RDF syntax. The file MUST contain, with `schema:` meaning `https://schema.org/`: exactly one object class as `rdf:type` (see "Object Storage Layout"); `schema:name` (the title); `schema:dateCreated` and `schema:dateModified`. Sources MUST include `schema:url`. Attachments MUST include `schema:encodingFormat`. Other `rdf:type` values MAY be present and SHALL NOT change behaviour.

The system SHALL read only the standard forms. The legacy forms `cerbo:type`, `cerbo:title`, `cerbo:original-url`, `cerbo:mime-type`, `schema:` bound to `cerbo://ontology/schema/` and the legacy `cerbo:` classes SHALL NOT be read.

Page and Source objects MAY include two additional Turtle predicates that govern how the object is exposed in the materialised symlink tree (see the `vault-symlink` capability):

- `cerbo:slug` — string, kebab-case ASCII, no `/`, no leading or trailing `-`, 1..=80 characters. Identifies the leaf name in the symlink tree.
- `cerbo:virtualPath` — string, POSIX-style relative path, no leading or trailing `/`, no `.` or `..` segments, no empty segments, no NUL bytes. Identifies the nested directory structure that contains the leaf. An empty string or a missing predicate means the page lives directly at the symlink-tree root.

These two predicates are **independent**: changing one does not constrain the other. The combined value `<virtualPath>/<slug>` SHALL be unique repository-wide. Objects without these predicates remain valid; the symlink command derives `slug` from the title (`schema:name`) at materialisation time and treats `virtualPath` as empty.

#### Scenario: Page meta.ttl content
- **WHEN** reading `meta.ttl` for a product page
- **THEN** it SHALL contain `rdf:type <https://schema.org/NoteDigitalDocument>`
- **THEN** it SHALL NOT contain any `cerbo://system/ontology/` class
- **THEN** it SHALL contain `<https://schema.org/name>` with the page title
- **THEN** it SHALL contain `<https://schema.org/dateCreated>` and `<https://schema.org/dateModified>` as xsd:dateTime

#### Scenario: Type is visible to standard RDF tools
- **WHEN** a page's `meta.ttl` is loaded into any SPARQL engine
- **THEN** `SELECT ?s ?n WHERE { ?s a <https://schema.org/NoteDigitalDocument> ; <https://schema.org/name> ?n }` SHALL return the page's IRI and title

#### Scenario: Legacy meta.ttl is still readable
- **WHEN** `meta.ttl` contains `cerbo:type cerbo:Product`, `cerbo:title "Index"` and dates under `cerbo://ontology/schema/`
- **THEN** reading the object SHALL fail with an error naming the UUID, since legacy forms are no longer read

#### Scenario: Ambiguous object class
- **WHEN** a `meta.ttl` has both `rdf:type schema:NoteDigitalDocument` and `rdf:type schema:WebPage`
- **THEN** reading the object SHALL fail with an error naming the UUID and both classes
- **THEN** the object SHALL NOT be written or treated as either class

#### Scenario: Extra unrelated class
- **WHEN** a user adds `rdf:type <https://schema.org/Recipe>` to a note's `meta.ttl` by hand
- **THEN** the note SHALL keep behaving as a note

#### Scenario: Source meta.ttl content
- **WHEN** reading `meta.ttl` for an imported source
- **THEN** it SHALL contain `rdf:type <https://schema.org/WebPage>`
- **THEN** it SHALL contain `<https://schema.org/url>` with the source URL
- **THEN** the object SHALL be read-only

#### Scenario: Attachment meta.ttl content
- **WHEN** reading `meta.ttl` for an attachment
- **THEN** it SHALL contain `rdf:type <https://schema.org/MediaObject>`
- **THEN** it SHALL contain `<https://schema.org/encodingFormat>` (e.g., "image/png")

#### Scenario: Page meta.ttl with slug and virtualPath
- **WHEN** reading `meta.ttl` for a page that has been assigned `cerbo:slug "ownership"` and `cerbo:virtualPath "notes/rust"`
- **THEN** both predicates SHALL be present as independent Turtle triples
- **THEN** they SHALL NOT be stored as a compound key

#### Scenario: Slug shape constraint
- **WHEN** any `cerbo:slug` value is read or written
- **THEN** the value SHALL be 1..=80 characters, lowercase ASCII kebab-case, with no `/` and no leading or trailing `-`

#### Scenario: virtualPath shape constraint
- **WHEN** any `cerbo:virtualPath` value is read or written
- **THEN** the value SHALL NOT have a leading or trailing `/`
- **THEN** the value SHALL NOT contain `.` or `..` segments
- **THEN** the value SHALL NOT contain empty segments or NUL bytes

#### Scenario: Combined path uniqueness
- **WHEN** two or more Page or Source objects in the same repository each declare a `cerbo:slug` (and optionally a `cerbo:virtualPath`)
- **THEN** their rendered combined paths `<virtualPath>/<slug>` SHALL be distinct

#### Scenario: Backwards compatibility with pages lacking the new predicates
- **WHEN** a page's `meta.ttl` lacks `cerbo:slug` and `cerbo:virtualPath`
- **THEN** the object remains valid for reading and writing
- **THEN** consumers SHALL derive a slug from the title and treat `virtualPath` as empty

### Requirement: Object metadata is valid Turtle
`meta.ttl` SHALL be a syntactically valid Turtle document that any conformant RDF parser can
read. Its subject SHALL be the object's vault-relative IRI `<cerbo:///<uuid>>`. Every prefix used in
the document SHALL be declared in it, and the document SHALL contain exactly one statement
terminator per statement.

#### Scenario: Metadata parses with a conformant Turtle parser
- **WHEN** any object's `meta.ttl` is parsed by a conformant Turtle parser
- **THEN** parsing SHALL succeed with no syntax errors

#### Scenario: Subject is the object's own IRI
- **WHEN** the object with UUID `f7e435db-9740-4a2a-8e57-b439c4f8bb18` writes its metadata
- **THEN** the subject SHALL be `<cerbo:///f7e435db-9740-4a2a-8e57-b439c4f8bb18>`
- **THEN** two distinct objects SHALL NOT share a subject IRI

#### Scenario: All prefixes used are declared
- **WHEN** `meta.ttl` uses a prefixed name
- **THEN** that prefix SHALL be declared in the same document

