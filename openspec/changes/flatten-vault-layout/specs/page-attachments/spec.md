# Spec Delta

## MODIFIED Requirements

### Requirement: Attachment as object
The system SHALL store an attachment as its own object in `vault/<uuid>/`: the file itself plus a `meta.ttl` that types the object `schema:MediaObject` and records the MIME type in `schema:encodingFormat`. The object SHALL have no `page.md`. A file named `meta.ttl` or `page.md` SHALL be stored as `attachment-<name>` and keep its own name as the title. Adding an attachment SHALL NOT change any page: a page uses an attachment only by linking to it.

#### Scenario: Add an attachment
- **WHEN** the file `/path/to/file.png` is added as an attachment
- **THEN** a new UUID is generated for the attachment
- **THEN** the file is copied to `vault/<uuid-attachment>/file.png` and the source is kept
- **THEN** `meta.ttl` types the object `schema:MediaObject` with `schema:encodingFormat "image/png"`
- **THEN** no page file is written

#### Scenario: Attachment storage layout
- **WHEN** listing contents of `vault/<uuid-attachment>/`
- **THEN** it SHALL contain the binary file (e.g., `image.png`)
- **THEN** it SHALL contain `meta.ttl` with attachment metadata
- **THEN** it SHALL NOT contain `page.md`

#### Scenario: A failed copy leaves nothing behind
- **WHEN** copying the file into the vault fails
- **THEN** no object directory for the attachment remains

### Requirement: Delete page attachment
The system SHALL allow users to delete an attachment object. Deleting moves `vault/<uuid>/` to the vault trash, like any other object. Pages that link to the attachment SHALL NOT be edited.

#### Scenario: Deleting an attachment
- **WHEN** the attachment `<uuid-attachment>` is deleted
- **THEN** `vault/<uuid-attachment>/` no longer exists
- **THEN** its files are in `trash/`
- **THEN** the pages that linked to it keep their text, and the attachment no longer shows in their attachment lists
