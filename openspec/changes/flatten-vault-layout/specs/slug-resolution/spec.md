# Spec Delta

## MODIFIED Requirements

### Requirement: Resolve wikilink to page
The system SHALL resolve a `[[Title]]` wikilink to a page by matching the title against the
titles recorded in objects' `meta.ttl`. Resolution SHALL be case-insensitive. The system
SHALL NOT depend on any single on-disk index file for this lookup; the title set SHALL be
derivable entirely from the objects in the vault.

#### Scenario: Exact title match
- **WHEN** the wikilink text is "Rust Ownership" and an object's `meta.ttl` records that title
- **THEN** the link resolves to `vault/<uuid>/page.md`

#### Scenario: Lowercase link text
- **WHEN** the wikilink text is "rust ownership" (case-insensitive match for "Rust Ownership")
- **THEN** the link resolves to `vault/<uuid>/page.md`

#### Scenario: No matching page
- **WHEN** the wikilink text does not match the title of any object in the vault
- **THEN** the link is marked as broken and the user is offered the option to create the page

#### Scenario: Resolution survives a missing or stale cache
- **WHEN** any derived title lookup is absent, empty, or out of date
- **THEN** resolution SHALL still return the correct result by consulting the objects themselves
