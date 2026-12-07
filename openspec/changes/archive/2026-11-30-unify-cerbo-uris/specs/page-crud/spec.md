## MODIFIED Requirements

### Requirement: Write page content

The system SHALL write updated markdown content to a page's `page.md` atomically, update its own `meta.ttl` and `annotations.ttl`, and update the page's triples in the semantic index. It SHALL NOT write any other object's files. The system SHALL NOT write to `type: :Source` pages (read-only).

#### Scenario: Save page content
- **WHEN** the frontend provides a UUID and updated markdown content via `page_write`
- **THEN** the content is written to `.cerbo/objects/<uuid>/page.md`
- **THEN** `meta.ttl` `schema:dateModified` is updated
- **THEN** the page's outgoing `cerbo://` links are recorded in the semantic index
- **THEN** no file outside `.cerbo/objects/<uuid>/` is modified

#### Scenario: Write to source type (read-only)
- **WHEN** the user attempts to write to a page with `type: :Source` in `meta.ttl`
- **THEN** the system SHALL return an error "Cannot write to source type (read-only)"
- **THEN** no changes are written to disk

#### Scenario: Link removed on save
- **WHEN** a page previously linked to `cerbo:///<uuid-b>` and the user saves without that link
- **THEN** B's backlinks SHALL NOT include the page
- **THEN** no file of object B SHALL be modified
