# Spec Delta

## MODIFIED Requirements

### Requirement: Create page
The system SHALL create a new page by generating a UUID v4, creating `vault/<uuid>/`
directory, and writing `page.md` with the title as H1 heading. The system SHALL write
`meta.ttl` with `type: :Page` (or `:Product`). The system SHALL automatically populate
`cerbo:slug` in `meta.ttl` by deriving it from the title using the project slug algorithm
(kebab-case ASCII, deunicode-transliterated, lowercase, 1..=80 characters, fallback to
`untitled-<first-8-of-uuid>` for empty results). Callers MAY optionally supply an initial
`cerbo:virtualPath`; if omitted, the predicate SHALL NOT be written (equivalent to placing
the page at the symlink-tree root). The UI SHALL provide a focused modal dialog for this
operation. Page creation SHALL NOT write to any vault-wide index file, and no existing
object's files SHALL be rewritten. The only file outside the new object's directory that a
create MAY write is the Cerbo block of `README.md` (see `vault-guide-files`).

#### Scenario: Create page with valid title
- **WHEN** the user creates a page with title "Rust Ownership" via the New Page dialog
- **THEN** a UUID v4 is generated (e.g., `<uuid-page>`)
- **THEN** directory `vault/<uuid-page>/` is created
- **THEN** `page.md` is created with content `# Rust Ownership`
- **THEN** `meta.ttl` is created with `type: :Page`, `:title "Rust Ownership"`, and `cerbo:slug "rust-ownership"`
- **THEN** the system SHALL switch the editor to "Write" mode for the new page
- **THEN** no vault-wide index file SHALL be written

#### Scenario: Create page with existing title
- **WHEN** the user creates a page whose title matches an existing page's title
- **THEN** a new UUID is still generated (titles are not unique identifiers)
- **THEN** both pages exist with different UUIDs
- **THEN** both pages SHALL remain individually resolvable by UUID
- **THEN** the auto-generated `cerbo:slug` for the new page may collide with the existing page's slug; this collision is surfaced by `cerbo index` and blocks `cerbo symlink` until the user resolves it by editing one of the slugs or virtualPaths

#### Scenario: Create page with explicit virtualPath
- **WHEN** a caller creates a page and supplies `cerbo:virtualPath "notes/rust"`
- **THEN** `meta.ttl` SHALL include `cerbo:virtualPath "notes/rust"` as an independent Turtle triple

#### Scenario: Create page with title that transliterates to empty
- **WHEN** the user creates a page whose title slugifies to an empty string (e.g. emoji-only title)
- **THEN** `cerbo:slug` SHALL be set to `untitled-<first-8-chars-of-uuid>`

#### Scenario: Create page without explicit virtualPath
- **WHEN** the user creates a page without supplying `cerbo:virtualPath`
- **THEN** `meta.ttl` SHALL NOT contain a `cerbo:virtualPath` predicate

#### Scenario: Create page in a large vault
- **WHEN** the user creates a page in a vault that already contains 137 pages
- **THEN** the operation SHALL write only files inside the new object's own directory, plus the Cerbo block of `README.md`
- **THEN** no existing object's files SHALL be rewritten

### Requirement: Read page
The system SHALL read the raw markdown content of a page from `vault/<uuid>/page.md` using the UUID identifier. The frontend SHALL render the page title from the first level-1 heading (`# `) within the content in the preview mode.

#### Scenario: Read existing page
- **WHEN** the frontend requests the content of a page by UUID
- **THEN** the system returns the raw markdown string from `vault/<uuid>/page.md`
- **THEN** the frontend renders the markdown preview with the title included as the first heading

#### Scenario: Read non-existent page
- **WHEN** the frontend requests a UUID that does not exist
- **THEN** the system SHALL return an error indicating the page does not exist

### Requirement: Delete page
The system SHALL delete a page by relocating its entire `vault/<uuid>/` directory
into the vault's trash area, as specified by the `object-trash` capability. The system SHALL
NOT delete `type: :Source` pages. The operation MUST require confirmation via a modal dialog.
The page's files SHALL be recoverable from the trash; the operation SHALL NOT destroy content.

#### Scenario: Delete existing page
- **WHEN** the user triggers a delete operation for a page with `type: :Page`
- **THEN** the system SHALL display a confirmation modal showing the page title
- **WHEN** the user confirms the deletion
- **THEN** the directory `vault/<uuid>/` SHALL no longer exist
- **THEN** the page's files SHALL exist under `trash/` with their content preserved
- **THEN** the page's triples, including its outgoing links, SHALL be removed from the semantic index
- **THEN** no other object's files SHALL be written

#### Scenario: Delete source type (read-only)
- **WHEN** the user attempts to delete a page with `type: :Source`
- **THEN** the system SHALL return an error "Cannot delete source type (read-only)"
- **THEN** no files or folders are removed or relocated

#### Scenario: Deleted page is not resurrected by a later save
- **WHEN** a page has been deleted and another page still linking to it is saved
- **THEN** the deleted object's directory SHALL NOT be recreated under `vault/`

### Requirement: List pages
The system SHALL return a list of all pages by scanning `vault/` directories that contain `page.md`. Each entry SHALL include `uuid` and `title`. The command SHALL NOT accept a `vaultId` parameter — page storage is global within the app context.

#### Scenario: page_list returns uuid entries
- **WHEN** the frontend calls `invoke('page_list')` without a `vaultId`
- **THEN** the system returns one entry per object with `page.md` and a valid page type
- **THEN** each entry includes `uuid` (UUID v4 string) and `title` (from `meta.ttl`)
- **THEN** no entry includes a `slug` field

#### Scenario: page_list ignores vaultId parameter
- **WHEN** `page_list` is invoked with any extra parameter
- **THEN** the extra parameter is ignored
- **THEN** all pages in the configured objects directory are returned

### Requirement: Import source page
The system SHALL import a URL as a new page with `type: :Source` (read-only). The system SHALL fetch the URL content, convert to markdown if needed, and store in `vault/<uuid>/page.md`.

#### Scenario: Import page from URL
- **WHEN** user runs `cerbo import https://example.com/page`
- **THEN** a new UUID is generated
- **THEN** content is fetched and stored in `vault/<uuid>/page.md`
- **THEN** `meta.ttl` is created with `type: :Source` and `:original-url`
- **THEN** the page is read-only (cannot be written or deleted)

### Requirement: Resolve UUID to path
The system SHALL provide `cerbo resolve <uuid>` command that returns the local filesystem path to the object's primary file based on its type.

#### Scenario: Resolve page UUID
- **WHEN** user runs `cerbo resolve <uuid-page>`
- **THEN** the system returns `/path/to/vault/vault/<uuid-page>/page.md`

#### Scenario: Resolve attachment UUID
- **WHEN** user runs `cerbo resolve <uuid-attachment>`
- **THEN** the system detects the binary filename from the attachment directory
- **THEN** returns `/path/to/vault/vault/<uuid-attachment>/filename`

### Requirement: Write page content

The system SHALL write updated markdown content to a page's `page.md` atomically, update its own `meta.ttl` and `annotations.ttl`, and update the page's triples in the semantic index. It SHALL NOT write any other object's files. The system SHALL NOT write to `type: :Source` pages (read-only).

#### Scenario: Save page content
- **WHEN** the frontend provides a UUID and updated markdown content via `page_write`
- **THEN** the content is written to `vault/<uuid>/page.md`
- **THEN** `meta.ttl` `schema:dateModified` is updated
- **THEN** the page's outgoing `cerbo://` links are recorded in the semantic index
- **THEN** no file outside `vault/<uuid>/` is modified

#### Scenario: Write to source type (read-only)
- **WHEN** the user attempts to write to a page with `type: :Source` in `meta.ttl`
- **THEN** the system SHALL return an error "Cannot write to source type (read-only)"
- **THEN** no changes are written to disk

#### Scenario: Link removed on save
- **WHEN** a page previously linked to `cerbo:///<uuid-b>` and the user saves without that link
- **THEN** B's backlinks SHALL NOT include the page
- **THEN** no file of object B SHALL be modified
