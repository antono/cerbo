# Page CRUD

## Purpose
Enable creating, reading, updating, and deleting pages within a vault using UUID-based object storage.

## Requirements

### Requirement: Create page
The system SHALL create a new page by generating a UUID v4, creating the `vault/<uuid>/`
directory, and writing `page.md` with the title as H1 heading. The system SHALL write
`meta.ttl` with the class `schema:NoteDigitalDocument`. The system SHALL automatically populate
`cerbo:slug` in `meta.ttl` by deriving it from the title using the project slug algorithm
(kebab-case ASCII, deunicode-transliterated, lowercase, 1..=80 characters, fallback to
`untitled-<first-8-of-uuid>` for empty results). Callers MAY optionally supply an initial
`cerbo:virtualPath`; if omitted, the predicate SHALL NOT be written (equivalent to placing
the page at the symlink-tree root). The desktop UI SHALL create the page at once, with no
dialog: the page is titled "Untitled", opens in "Write" mode with the title text of its H1
selected, so typing names it (the H1 edit updates the title on save). The desktop SHALL NOT
ask for a slug. A page made from a folder of the tree ("New page here") gets that folder as
its `cerbo:virtualPath`; one made while the sidebar shows a view is also added to that view.
Page creation SHALL NOT write to any vault-wide index file, and its cost SHALL NOT
grow with the number of pages already in the vault.

#### Scenario: Create page from the desktop
- **WHEN** the user presses `Ctrl+N` in the desktop app
- **THEN** a page titled "Untitled" is created at once and opened in "Write" mode
- **THEN** the text `Untitled` of its H1 is selected in the editor
- **WHEN** the user types "Rust Ownership"
- **THEN** after the autosave the page's title is "Rust Ownership"

#### Scenario: Create page with valid title
- **WHEN** a page is created with title "Rust Ownership"
- **THEN** a UUID v4 is generated (e.g., `<uuid-page>`)
- **THEN** directory `vault/<uuid-page>/` is created
- **THEN** `page.md` is created with content `# Rust Ownership`
- **THEN** `meta.ttl` is created with the class `schema:NoteDigitalDocument`, `schema:name "Rust Ownership"` and `cerbo:slug "rust-ownership"`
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
- **THEN** no existing object's files SHALL be rewritten
- **THEN** outside the new object's own directory, only the Cerbo blocks of `README.md` and `AGENTS.md` MAY change

### Requirement: Read page
The system SHALL read the raw markdown content of a page from `vault/<uuid>/page.md` using the UUID identifier. The frontend SHALL render the page title from the first level-1 heading (`# `) within the content in the preview mode.

#### Scenario: Read existing page
- **WHEN** the frontend requests the content of a page by UUID
- **THEN** the system returns the raw markdown string from `vault/<uuid>/page.md`
- **THEN** the frontend renders the markdown preview with the title included as the first heading

#### Scenario: Read non-existent page
- **WHEN** the frontend requests a UUID that does not exist
- **THEN** the system SHALL return an error indicating the page does not exist

### Requirement: Unified Editor Interface
The system SHALL provide a unified editor interface using a tabbed layout ("Write" and "Preview") to switch between editing and viewing modes. The "Write" tab SHALL be a live preview editor as specified by the `live-preview-editing` capability, and the "Preview" tab SHALL render the page as specified by the `markdown-rendering` capability. The editor SHALL support a standard set of plugins for enhanced productivity.

#### Scenario: Switching to preview mode
- **WHEN** the user selects the "Preview" tab in the editor
- **THEN** the system SHALL render the markdown content as HTML, including the page title
- **THEN** the system SHALL attach interactive handlers to wikilinks within the preview

#### Scenario: Using enhanced editor features
- **WHEN** the user types markdown in the "Write" tab
- **THEN** the system SHALL provide syntax highlighting for code blocks
- **THEN** the system SHALL support emoji shortcodes and a file attachment picker
- **THEN** the system SHALL hide markdown syntax outside the element under the caret and show it within that element

#### Scenario: Keyboard-driven mode switching
- **WHEN** the user is in preview mode and presses `i` or `Ctrl+I` (Linux/Windows) or `Cmd+I` (Mac)
- **THEN** the system SHALL switch to the "Write" (edit) mode and focus the editor
- **WHEN** the user is in edit mode and presses `Esc`
- **THEN** the system SHALL switch to the "Preview" mode

### Requirement: Delete page
The system SHALL delete a page by relocating its entire `vault/<uuid>/` directory
into the vault's trash area, as specified by the `object-trash` capability. The operation MUST require confirmation via a modal dialog.
The page's files SHALL be recoverable from the trash; the operation SHALL NOT destroy content.

#### Scenario: Delete existing page
- **WHEN** the user triggers a delete operation for a note
- **THEN** the system SHALL display a confirmation modal showing the page title
- **WHEN** the user confirms the deletion
- **THEN** the directory `vault/<uuid>/` SHALL no longer exist
- **THEN** the page's files SHALL exist under `trash/` with their content preserved
- **THEN** the page's triples, including its outgoing links, SHALL be removed from the semantic index
- **THEN** no other object's files SHALL be written

#### Scenario: Delete source type (read-only)
- **WHEN** the user deletes an object whose `meta.ttl` still records `schema:WebPage` (a Source from an older version)
- **THEN** it is deleted as a note: its files move to the trash

#### Scenario: Deleted page is not resurrected by a later save
- **WHEN** a page has been deleted and another page still linking to it is saved
- **THEN** the deleted object's directory SHALL NOT be recreated under `vault/`

### Requirement: Rename page
The system SHALL rename a page by updating its `schema:name` in `meta.ttl` and its H1 heading in `page.md` using the `page_update_title(uuid, newTitle)` Tauri command. The page's UUID and directory location SHALL NOT change. The UI SHALL provide a focused modal dialog showing the current title. The former slug-based `page_rename` command SHALL NOT be used.

#### Scenario: Rename page via page_update_title
- **WHEN** the user provides a new title "Advanced Rust" for a page via the rename dialog
- **THEN** `page_update_title` updates `schema:name` in `meta.ttl` to "Advanced Rust"
- **THEN** the first H1 heading in `page.md` is updated to `# Advanced Rust`
- **THEN** the UUID and directory location SHALL NOT change
- **THEN** `page_list` subsequently returns the updated title for this UUID

#### Scenario: page_rename command is not registered
- **WHEN** any caller invokes `page_rename`
- **THEN** the call SHALL fail — the command is not registered in the Tauri invoke handler

### Requirement: Bidirectional Title Sync
The system SHALL maintain synchronization between the page's metadata (title in `meta.ttl`)
and the first H1 heading in its markdown content. `meta.ttl` SHALL be the authoritative
source of a page's title for all listings and lookups; the H1 SHALL NOT be scraped as a
substitute.

#### Scenario: Update title via markdown
- **WHEN** the user edits the first `# Heading` in the markdown editor
- **THEN** after the auto-save delay, the system SHALL update `meta.ttl` `schema:name` to match
- **THEN** the sidebar and internal state SHALL update to reflect the new title
- **THEN** no vault-wide index file SHALL be written

#### Scenario: Update markdown via rename dialog
- **WHEN** the user renames a page via the modal dialog
- **THEN** the system SHALL update the first `# Heading` in the `page.md` file to match the new title

#### Scenario: Page listing reads titles from metadata
- **WHEN** the system lists the pages in a vault
- **THEN** each page's title SHALL be read from its `meta.ttl`
- **THEN** `page.md` SHALL NOT be read in order to determine a title

#### Scenario: Page whose body H1 disagrees with its metadata
- **WHEN** a page's `page.md` H1 was changed outside Cerbo and no longer matches `meta.ttl` `schema:name`
- **THEN** page listings SHALL show the title recorded in `meta.ttl`

#### Scenario: Title containing Turtle-significant characters
- **WHEN** the user renames a page to `He said "hi"` via the rename dialog
- **THEN** `meta.ttl` SHALL remain a valid Turtle document
- **THEN** subsequent listings SHALL show exactly `He said "hi"`

### Requirement: Mandatory Title in Markdown
The system SHALL ensure that every page has an H1 heading in its markdown content. If a title is missing after an edit or save operation, the system SHALL automatically infer one.

#### Scenario: Save page without H1 heading
- **WHEN** the user saves a page (via editor auto-save or CLI) that lacks an H1 heading (`# Title`)
- **THEN** the system SHALL infer a title from the current page metadata (`meta.ttl` `schema:name`)
- **THEN** the system SHALL prepend the inferred title as an H1 heading to the markdown content before writing to disk

### Requirement: List pages
The system SHALL return a list of all pages by scanning `vault/` directories that contain `page.md`, leaving out agent memories. Each entry SHALL include `uuid`, `title` and `virtualPath`, where `virtualPath` is the page's `cerbo:virtualPath` string or `null` when the predicate is absent or empty. The command SHALL NOT accept a `vaultId` parameter — page storage is global within the app context.

#### Scenario: page_list returns uuid entries
- **WHEN** the frontend calls `invoke('page_list')` without a `vaultId`
- **THEN** the system returns one entry per object with `page.md`, except agent memories
- **THEN** each entry includes `uuid` (UUID v4 string), `title` (from `meta.ttl`) and `virtualPath`
- **THEN** no entry includes a `slug` field

#### Scenario: page_list ignores vaultId parameter
- **WHEN** `page_list` is invoked with any extra parameter
- **THEN** the extra parameter is ignored
- **THEN** all pages of the open vault are returned

#### Scenario: virtualPath values
- **WHEN** one page has `cerbo:virtualPath "notes/rust"` and another has no such predicate
- **THEN** the first entry has `virtualPath: "notes/rust"`
- **THEN** the second entry has `virtualPath: null`

#### Scenario: Invalid stored path is reported as null
- **WHEN** a page's `meta.ttl` holds a `cerbo:virtualPath` that fails validation
- **THEN** its entry has `virtualPath: null` and the page is listed at the root
- **THEN** the invalid value is left on disk for `cerbo index` to report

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

The system SHALL write updated markdown content to a page's `page.md` atomically, update its own `meta.ttl` and `annotations.ttl`, and update the page's triples in the semantic index. It SHALL NOT write any other object's files.

#### Scenario: Save page content
- **WHEN** the frontend provides a UUID and updated markdown content via `page_write`
- **THEN** the content is written to `vault/<uuid>/page.md`
- **THEN** `meta.ttl` `schema:dateModified` is updated
- **THEN** the page's outgoing `cerbo://` links are recorded in the semantic index
- **THEN** no file outside `vault/<uuid>/` is modified

#### Scenario: Write to source type (read-only)
- **WHEN** the user writes to an object whose `meta.ttl` still records `schema:WebPage` (a Source from an older version)
- **THEN** the text is written as for a note
- **THEN** no error about a read-only type is returned

#### Scenario: Link removed on save
- **WHEN** a page previously linked to `cerbo:///<uuid-b>` and the user saves without that link
- **THEN** B's backlinks SHALL NOT include the page
- **THEN** no file of object B SHALL be modified
