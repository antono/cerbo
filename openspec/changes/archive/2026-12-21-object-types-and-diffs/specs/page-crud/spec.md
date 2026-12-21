## MODIFIED Requirements

### Requirement: Delete page
The system SHALL delete a page by relocating its entire `.cerbo/objects/<uuid>/` directory
into the vault's trash area, as specified by the `object-trash` capability. The operation MUST require confirmation via a modal dialog.
The page's files SHALL be recoverable from the trash; the operation SHALL NOT destroy content.

#### Scenario: Delete existing page
- **WHEN** the user triggers a delete operation for a page with `type: :Page`
- **THEN** the system SHALL display a confirmation modal showing the page title
- **WHEN** the user confirms the deletion
- **THEN** the directory `.cerbo/objects/<uuid>/` SHALL no longer exist
- **THEN** the page's files SHALL exist under `.cerbo/trash/` with their content preserved
- **THEN** the page's triples, including its outgoing links, SHALL be removed from the semantic index
- **THEN** no other object's files SHALL be written

#### Scenario: Delete source type (read-only)
- **WHEN** the user deletes an object whose `meta.ttl` still records `schema:WebPage` (a Source from an older version)
- **THEN** it is deleted as a note: its files move to the trash

#### Scenario: Deleted page is not resurrected by a later save
- **WHEN** a page has been deleted and another page still linking to it is saved
- **THEN** the deleted object's directory SHALL NOT be recreated under `.cerbo/objects/`

### Requirement: Write page content

The system SHALL write updated markdown content to a page's `page.md` atomically, update its own `meta.ttl` and `annotations.ttl`, and update the page's triples in the semantic index. It SHALL NOT write any other object's files.

#### Scenario: Save page content
- **WHEN** the frontend provides a UUID and updated markdown content via `page_write`
- **THEN** the content is written to `.cerbo/objects/<uuid>/page.md`
- **THEN** `meta.ttl` `schema:dateModified` is updated
- **THEN** the page's outgoing `cerbo://` links are recorded in the semantic index
- **THEN** no file outside `.cerbo/objects/<uuid>/` is modified

#### Scenario: Write to source type (read-only)
- **WHEN** the user writes to an object whose `meta.ttl` still records `schema:WebPage` (a Source from an older version)
- **THEN** the text is written as for a note
- **THEN** no error about a read-only type is returned

#### Scenario: Link removed on save
- **WHEN** a page previously linked to `cerbo:///<uuid-b>` and the user saves without that link
- **THEN** B's backlinks SHALL NOT include the page
- **THEN** no file of object B SHALL be modified

## REMOVED Requirements

### Requirement: Import source page
**Reason**: The read-only Source type and `cerbo import <url>` are removed (spec `object-types`): an agent with search writes a better note from a web page than a copy of its raw HTML.
**Migration**: Write a note with the page's content (or ask the agent to). A `meta.ttl` that still records `schema:WebPage` reads as a Note.
