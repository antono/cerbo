# Wikilink Editing

## Purpose
Provide a rich editing experience for creating and navigating internal `cerbo:///<uuid>` links.

## Requirements

### Requirement: Link format in page.md
The system SHALL write internal links into `page.md` as `[Link Text](cerbo:///<uuid>)`. The system SHALL NOT insert `[[Page Title]]` syntax, but a `[[Page Title]]` already in a page SHALL still render as a link to the page with that title. Links SHALL NOT include `/page.md` or filename suffix.

#### Scenario: Create link to page
- **WHEN** user creates a link to another page
- **THEN** the markdown SHALL be `[Page Title](cerbo:///<uuid>)`
- **THEN** the link SHALL NOT use `[[Page Title]]` syntax
- **THEN** the link SHALL NOT include `/page.md` suffix

#### Scenario: Create link to attachment
- **WHEN** user creates a link to an attachment (image, PDF, etc.)
- **THEN** the markdown SHALL be `![Alt](cerbo:///<uuid>)` or `[Text](cerbo:///<uuid>)`
- **THEN** the link SHALL NOT include the filename in the URL

### Requirement: Link resolution
The system SHALL resolve `cerbo:///<uuid>` links to the object stored in `vault/<uuid>/`, by its
metadata in `meta.ttl`. A directory alone SHALL NOT constitute existence. A directory that holds
a `page.md` but no `meta.ttl` SHALL be treated as a note titled "Untitled".

#### Scenario: Resolve page link
- **WHEN** `page.md` contains `[Rust](cerbo:///<uuid>)` and the object is a note
- **THEN** the link resolves to its `page.md`

#### Scenario: Resolve a link to another kind of object
- **WHEN** the link names an attachment, a database, a canvas or a view
- **THEN** opening it SHALL show the object the way its kind is opened

#### Scenario: Resolve link to a non-existent UUID
- **WHEN** the user clicks a link with a non-existent UUID
- **THEN** the application SHALL say that nothing in the vault has that id and SHALL stay on the current page

#### Scenario: Empty directory does not resolve
- **WHEN** `vault/<uuid>/` exists but contains neither `meta.ttl` nor `page.md`
- **THEN** resolution SHALL report the object as not found

#### Scenario: Malformed UUID is never used as a path
- **WHEN** a link's UUID is not a syntactically valid UUID
- **THEN** the link SHALL NOT resolve to an object
- **THEN** the value SHALL NOT be used to construct a filesystem path

### Requirement: Link syntax highlighting
The editor SHALL style the text of `[Text](cerbo:///<uuid>)` links and `[[Title]]` wikilinks distinctly: resolved links in one style, broken links (no such object or page) in another. The preview SHALL mark `[[Title]]` wikilinks to a missing page as broken.

#### Scenario: Render resolved link
- **WHEN** the editor contains `[Rust Ownership](cerbo:///<uuid>)` and the UUID exists
- **THEN** the link is rendered as an inline element with a resolved style

#### Scenario: Render broken link
- **WHEN** the editor contains `[Nonexistent](cerbo:///<uuid>)` with a well-formed UUID that no object has
- **THEN** the link is rendered with a broken style

### Requirement: Link navigation
The system SHALL open the target object when the user clicks a resolved `cerbo:///<uuid>` link in the preview, or `Ctrl`/`Cmd`-clicks it in the editor (a plain click there only places the caret).

#### Scenario: Click resolved link
- **WHEN** the user clicks a resolved `[Text](cerbo:///<uuid>)` link in the preview
- **THEN** the application opens the target object

#### Scenario: Click broken cerbo link
- **WHEN** the user clicks a `cerbo:` link with a non-existent UUID in the preview
- **THEN** the application SHALL show that nothing has that id, and SHALL NOT create a page

#### Scenario: Click broken wikilink
- **WHEN** the user clicks a `[[Title]]` wikilink in the preview and no page has that title
- **THEN** the application SHALL create a page with that title

### Requirement: Link autocomplete
The system SHALL provide autocomplete suggestions when the user types `[` (or `[[`, or
`](cerbo://`) followed by text in the editor, outside code. The suggestions SHALL be the vault's
objects, filtered by title, type or virtual path as the user continues typing. On selection, the
editor SHALL insert `[Title](cerbo:///<uuid>)`; after `](cerbo://` it SHALL replace only the URL.

#### Scenario: Trigger autocomplete
- **WHEN** the user begins typing a link in the editor
- **THEN** a dropdown appears listing objects of the active vault

#### Scenario: Filter autocomplete results
- **WHEN** the user types text matching "rust"
- **THEN** the dropdown filters to objects whose title, type or virtual path contains "rust"

#### Scenario: Select autocomplete suggestion
- **WHEN** the user selects a suggestion from the dropdown
- **THEN** the editor inserts `[Title](cerbo:///<uuid>)` and closes the dropdown

#### Scenario: Newly created page appears in autocomplete
- **WHEN** a page is created and autocomplete is triggered afterwards in the same session
- **THEN** the new page SHALL appear among the suggestions

#### Scenario: Trashed page does not appear in autocomplete
- **WHEN** a page has been deleted and autocomplete is triggered
- **THEN** the deleted page SHALL NOT appear among the suggestions
