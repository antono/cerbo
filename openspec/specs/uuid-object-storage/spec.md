# UUID Object Storage

## Purpose
Define the core UUID-based object storage model for Cerbo vaults, replacing slug-based page storage with a `vault/<uuid>/` layout.

## Requirements

### Requirement: Object Storage Layout
The system SHALL store every object under the `vault/<uuid>/` directory within the vault root.
Each object MUST have a `meta.ttl` file. Notes and agent memories MUST have `page.md`. A
database has `schema.toml` and `tables/<name>.csv`, a canvas `canvas.json`, a view `view.toml`.
Ontologies MUST have `ontology.ttl` and SHALL NOT have `page.md`. Attachments store their binary
file. Objects MAY have `annotations.ttl`. Objects SHALL NOT have a `backrefs.ttl`; backlinks are
derived data held only in the semantic index.

An object's class SHALL be exactly one of seven classes, which also decides its behaviour:
`schema:NoteDigitalDocument` (Note), `cerbo:AgentMemory` (Memory), `schema:Dataset` (Database),
`cerbo:Canvas` (Canvas), `schema:DefinedTermSet` (Ontology), `schema:ItemList` (View) and
`schema:MediaObject` (Attachment). See the `object-types` capability. An object that records
`schema:WebPage` (an imported page of an older version) SHALL read as a Note.

#### Scenario: Create new page object
- **WHEN** user runs `cerbo page create "My Page"`
- **THEN** a new UUID is generated (v4)
- **THEN** directory `vault/<uuid>/` is created
- **THEN** `page.md` is created with `# My Page` as content
- **THEN** `meta.ttl` is created recording the class `schema:NoteDigitalDocument`

#### Scenario: Object directory structure
- **WHEN** listing `vault/<uuid>/` contents
- **THEN** `meta.ttl` MUST exist
- **THEN** `page.md` exists for Note and Memory objects
- **THEN** `ontology.ttl` exists for the Ontology type, and `page.md` does not
- **THEN** binary file exists for Attachment type
- **THEN** `backrefs.ttl` SHALL NOT exist, however many objects link to this one
- **THEN** `annotations.ttl` exists if the object has HackMD annotations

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
The system SHALL store object metadata in `meta.ttl` using Turtle RDF syntax. The file MUST contain, with `schema:` meaning `https://schema.org/`: exactly one object class as `rdf:type` (see "Object Storage Layout"); `schema:name` (the title); `schema:dateCreated` and `schema:dateModified`. Imported ontologies record the address they came from as `schema:url`. Attachments MUST include `schema:encodingFormat`. Other `rdf:type` values MAY be present and SHALL NOT change behaviour.

The system SHALL read only the standard forms. The legacy forms `cerbo:type`, `cerbo:title`, `cerbo:original-url`, `cerbo:mime-type`, `schema:` bound to `cerbo://ontology/schema/` and the legacy `cerbo:` classes SHALL NOT be read.

Objects MAY include two additional Turtle predicates that govern where the object is shown: in the sidebar tree and, for Notes, in the materialised symlink tree (see the `vault-symlink` capability):

- `cerbo:slug` — string of ASCII letters, digits and `-`, no leading or trailing `-`, 1..=80 characters. Identifies the leaf name in the symlink tree. Slugs that Cerbo derives are lowercase kebab-case.
- `cerbo:virtualPath` — string, POSIX-style relative path, no leading or trailing `/`, no `.` or `..` segments, no empty segments, no NUL bytes. Identifies the nested directory structure that contains the leaf. An empty string or a missing predicate means the page lives directly at the symlink-tree root.

These two predicates are **independent**: changing one does not constrain the other. The combined value `<virtualPath>/<slug>` SHALL be unique repository-wide. A value that does not have this shape SHALL be ignored when read. Objects without these predicates remain valid; the symlink command derives `slug` from the title (`schema:name`) at materialisation time and treats `virtualPath` as empty.

#### Scenario: Page meta.ttl content
- **WHEN** reading `meta.ttl` for a note
- **THEN** it SHALL contain `rdf:type <https://schema.org/NoteDigitalDocument>`
- **THEN** it SHALL NOT contain any `cerbo://system/ontology/` class
- **THEN** it SHALL contain `<https://schema.org/name>` with the page title
- **THEN** it SHALL contain `<https://schema.org/dateCreated>` and `<https://schema.org/dateModified>` as xsd:dateTime

#### Scenario: Type is visible to standard RDF tools
- **WHEN** a page's `meta.ttl` is loaded into any SPARQL engine
- **THEN** `SELECT ?s ?n WHERE { ?s a <https://schema.org/NoteDigitalDocument> ; <https://schema.org/name> ?n }` SHALL return the page's IRI and title

#### Scenario: Old pre-Turtle meta.ttl is refused
- **WHEN** `meta.ttl` is in the old form that is not valid Turtle (`:type :Source`, `:title "Both"`)
- **THEN** reading the object SHALL fail with an error naming the UUID
- **THEN** the file SHALL NOT be changed

#### Scenario: Ambiguous object class
- **WHEN** a `meta.ttl` has both `rdf:type schema:NoteDigitalDocument` and `rdf:type schema:Dataset`
- **THEN** reading the object SHALL fail with an error naming the UUID and both classes
- **THEN** the object SHALL NOT be written or treated as either class

#### Scenario: Extra unrelated class
- **WHEN** a user adds `rdf:type <https://schema.org/Recipe>` to a note's `meta.ttl` by hand
- **THEN** the note SHALL keep behaving as a note

#### Scenario: Old imported page
- **WHEN** reading `meta.ttl` that records `rdf:type <https://schema.org/WebPage>`
- **THEN** the object SHALL read as a Note and SHALL NOT be read-only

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
- **THEN** the value SHALL be 1..=80 ASCII letters, digits and `-`, with no `/` and no leading or trailing `-`

#### Scenario: virtualPath shape constraint
- **WHEN** any `cerbo:virtualPath` value is read or written
- **THEN** the value SHALL NOT have a leading or trailing `/`
- **THEN** the value SHALL NOT contain `.` or `..` segments
- **THEN** the value SHALL NOT contain empty segments or NUL bytes

#### Scenario: Combined path uniqueness
- **WHEN** two or more Note objects in the same repository each declare a `cerbo:slug` (and optionally a `cerbo:virtualPath`)
- **THEN** their rendered combined paths `<virtualPath>/<slug>` SHALL be distinct

#### Scenario: Backwards compatibility with pages lacking the new predicates
- **WHEN** a page's `meta.ttl` lacks `cerbo:slug` and `cerbo:virtualPath`
- **THEN** the object remains valid for reading and writing
- **THEN** consumers SHALL derive a slug from the title and treat `virtualPath` as empty

### Requirement: Annotations TTL Structure
The system SHALL extract HackMD-style `[Text]{prefix:Type}` annotations from `page.md` and store them in `annotations.ttl` using Turtle RDF syntax. Each annotation SHALL be a blank node the page mentions (`<page> schema:mentions _:m`), with `schema:name` (the annotated text), `rdf:type` (the resolved type IRI, see `semantic-annotations`) and `cerbo:position` (`line:column`).

#### Scenario: Extract HackMD annotations
- **WHEN** `page.md` contains `[Berlin]{schema:Place}`
- **THEN** `annotations.ttl` SHALL contain `<page> schema:mentions _:m` where `_:m` has `schema:name "Berlin"` and `rdf:type <https://schema.org/Place>`

#### Scenario: Position tracking
- **WHEN** annotation starts at line 5, column 10
- **THEN** `annotations.ttl` SHALL contain `cerbo:position "5:10"`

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

### Requirement: Metadata literals are escaped and round-trip losslessly
All literal values written into `meta.ttl` SHALL be escaped so that any character a user can
type in a title is preserved exactly. Writing a value and reading it back SHALL yield the
original value, and re-serialising an unchanged object SHALL produce byte-identical output.

#### Scenario: Title containing a double quote
- **WHEN** a page title is `He said "hi"`
- **THEN** reading the title back SHALL yield exactly `He said "hi"`

#### Scenario: Title containing a newline
- **WHEN** a page title contains a newline character
- **THEN** reading the title back SHALL yield the title including the newline
- **THEN** the metadata document SHALL remain valid Turtle

#### Scenario: Title containing a backslash and non-ASCII text
- **WHEN** a page title is `C:\temp — заметки 🎉`
- **THEN** reading the title back SHALL yield exactly `C:\temp — заметки 🎉`

#### Scenario: Rewriting unchanged metadata is byte-stable
- **WHEN** an object's metadata is read and written back with no field changed
- **THEN** the resulting file SHALL be byte-identical to the original

### Requirement: Metadata fields are parsed by position, not substring search
Object metadata SHALL be interpreted by parsing the document's triples. A value's text SHALL
never be interpreted as a predicate, a type, or any other structural element.

#### Scenario: Title that looks like a type assertion
- **WHEN** a page title is `RDF :type :Source notes`
- **THEN** the object's type SHALL remain its actual type, taken from its class only
- **THEN** the title SHALL read back as exactly `RDF :type :Source notes`
- **THEN** the page SHALL remain writable and deletable

#### Scenario: Title that looks like an ontology type assertion
- **WHEN** a page title is `Notes on :type :Ontology usage`
- **THEN** the object SHALL continue to appear in page listings and the symlink tree
- **THEN** the object SHALL continue to be indexed

#### Scenario: Existing damaged metadata recovers without rewriting files
- **WHEN** a vault already contains an object whose title injected a type assertion
- **THEN** reading it after this change SHALL report its correct type and full title
- **THEN** recovery SHALL NOT require rewriting the file or running a migration
