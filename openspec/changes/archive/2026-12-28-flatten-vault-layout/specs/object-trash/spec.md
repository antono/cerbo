# Spec Delta

## MODIFIED Requirements

### Requirement: Delete moves objects to trash
Deleting an object SHALL relocate its directory into a trash area inside the vault rather
than removing its contents. The object SHALL no longer appear in page listings, link
resolution, or the materialised symlink tree.

#### Scenario: Delete a page
- **WHEN** the user deletes the page with UUID `<uuid>`
- **THEN** `vault/<uuid>/` SHALL no longer exist
- **THEN** the object's files SHALL exist under `trash/`
- **THEN** `page.md`, `meta.ttl`, and any other files in the object SHALL be preserved byte-for-byte

#### Scenario: Deleted page disappears from listings
- **WHEN** a page has been deleted
- **THEN** it SHALL NOT appear in the page list
- **THEN** it SHALL NOT appear in the materialised symlink tree after the next rebuild

#### Scenario: Deleted page no longer resolves
- **WHEN** a page has been deleted and its UUID is resolved
- **THEN** resolution SHALL report the object as not found

### Requirement: Trash is excluded from all vault operations
The trash area SHALL be treated as outside the live object set. Indexing, page listing, link
resolution, the semantic index, and symlink materialisation SHALL ignore it.

#### Scenario: Reindex ignores trash
- **WHEN** a full vault reindex runs and the trash contains deleted objects
- **THEN** no metadata or index entries SHALL be derived from trash contents
- **THEN** the reindex SHALL NOT report trash entries as problems

#### Scenario: Symlink rebuild ignores trash
- **WHEN** the symlink tree is rebuilt and the trash is non-empty
- **THEN** no symlink SHALL be created for any trashed object
- **THEN** the rebuild SHALL NOT treat the trash directory as unsafe content

#### Scenario: Links to a trashed object are broken, not resurrecting
- **WHEN** a live page still contains a link to a trashed object and that page is saved
- **THEN** the trashed object SHALL NOT be recreated under `vault/`
- **THEN** the link SHALL be reported as broken

### Requirement: Read-only objects cannot be deleted
Deletion SHALL continue to be refused for objects whose type is read-only, and the refusal
SHALL happen before anything is moved.

#### Scenario: Delete a source-type object
- **WHEN** the user attempts to delete an object whose type is read-only
- **THEN** the operation SHALL fail with an error stating the object is read-only
- **THEN** the object SHALL remain in `vault/` unchanged
- **THEN** no trash entry SHALL be created
