## MODIFIED Requirements

### Requirement: Tree projection from page metadata

The system SHALL build the symlink tree by reading each Note object's `meta.ttl` and projecting it to `<vault-root>/cerbo/<virtualPath>/<slug>.md`. Each segment of every page's `cerbo:virtualPath` SHALL be a real directory; pages sharing a `cerbo:virtualPath` SHALL be merged into the same directory. The leaf, named `<cerbo:slug>.md`, SHALL be a symlink. Pages with an empty or missing `cerbo:virtualPath` SHALL be placed directly under `<vault-root>/cerbo/`.

#### Scenario: Single page at root
- **WHEN** a page has `cerbo:slug "home"` and no `cerbo:virtualPath`
- **THEN** a symlink is created at `<vault-root>/cerbo/home.md`

#### Scenario: Nested page
- **WHEN** a page has `cerbo:slug "ownership"` and `cerbo:virtualPath "notes/rust"`
- **THEN** real directories `<vault-root>/cerbo/notes/` and `<vault-root>/cerbo/notes/rust/` exist
- **THEN** a symlink is created at `<vault-root>/cerbo/notes/rust/ownership.md`

#### Scenario: Multiple pages sharing a virtualPath
- **WHEN** page A has `(virtualPath="notes/rust", slug="ownership")` and page B has `(virtualPath="notes/rust", slug="lifetimes")`
- **THEN** `<vault-root>/cerbo/notes/rust/` is a single real directory
- **THEN** both `ownership.md` and `lifetimes.md` exist as symlinks inside it

### Requirement: Skip non-page objects

The system SHALL materialise only objects whose `meta.ttl` has the type Note (spec `object-types`). Objects of every other type, such as Ontology and Attachment, SHALL be skipped. Ontology objects exist for internal vocabulary registration; Attachment objects have no `page.md` content for editors to open.

#### Scenario: Ontology object is not symlinked
- **WHEN** the repository contains an ontology object and a page object
- **THEN** the page is symlinked under `<vault-root>/cerbo/`
- **THEN** the ontology object has no corresponding symlink anywhere in `<vault-root>/cerbo/`

#### Scenario: Attachment object is not symlinked
- **WHEN** the repository contains an attachment object and a page object
- **THEN** the page is symlinked under `<vault-root>/cerbo/`
- **THEN** the attachment object has no corresponding symlink anywhere in `<vault-root>/cerbo/`

#### Scenario: Object missing page.md is skipped with warning
- **WHEN** a Note object has no `page.md` file in its object directory
- **THEN** the object is skipped (no symlink created)
- **THEN** a warning is written to stderr identifying the UUID
