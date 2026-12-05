# Spec Delta

## MODIFIED Requirements

### Requirement: Link resolution
The system SHALL resolve `cerbo:///<uuid>` links by reading `vault/<uuid>/meta.ttl`.
An object SHALL be considered to exist only if it has readable metadata; the presence of a
directory alone SHALL NOT constitute existence.

#### Scenario: Resolve page link
- **WHEN** `page.md` contains `[Rust](cerbo:///<uuid>)`
- **THEN** the system reads `vault/<uuid>/meta.ttl`
- **THEN** if type is Page/Source/Ontology, it resolves to `page.md`
- **THEN** if type is Attachment, it resolves to the binary filename

#### Scenario: Resolve link to a non-existent UUID
- **WHEN** the user clicks a link with a non-existent UUID
- **THEN** the application offers to create a new page (and update the link to the new UUID)

#### Scenario: Directory without metadata does not resolve
- **WHEN** `vault/<uuid>/` exists but contains no `meta.ttl`
- **THEN** resolution SHALL report the object as not found
- **THEN** the object SHALL NOT be treated as writable

#### Scenario: Invalid UUID in link
- **WHEN** `page.md` contains `cerbo:///<non-existent-uuid>`
- **THEN** the system SHALL render the link as broken (e.g., with error styling)
- **THEN** the system SHALL NOT crash

#### Scenario: Malformed UUID is never used as a path
- **WHEN** a link's UUID is not a syntactically valid UUID
- **THEN** resolution SHALL fail with a broken-link result
- **THEN** the value SHALL NOT be used to construct a filesystem path
