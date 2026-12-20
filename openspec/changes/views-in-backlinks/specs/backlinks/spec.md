## MODIFIED Requirements

### Requirement: Backlinks are queried from the index

The backlinks of an object SHALL be every live page whose current `page.md` links to it, as recorded by `schema:citation` in the vault's semantic index, and every live view that lists it as a page node, as recorded by `schema:hasPart`, each with its UUID, title and object type. Query nodes SHALL NOT count. An entry SHALL appear once however many times it links. The list SHALL be ordered by title, then UUID.

#### Scenario: Page linked from two pages
- **WHEN** pages A and B both link to page T, and A links to it twice
- **THEN** T's backlinks SHALL be exactly A and B, each once, with their titles

#### Scenario: Page linked from nowhere
- **WHEN** no page links to T
- **THEN** T's backlinks SHALL be an empty list

#### Scenario: Linking page moved to trash
- **WHEN** page A links to T and A is deleted
- **THEN** T's backlinks SHALL NOT include A

#### Scenario: Page listed in a view
- **WHEN** the view "Work" has a page node for T and a query node that also returns page U
- **THEN** T's backlinks SHALL include "Work" with the type View
- **AND** U's backlinks SHALL NOT include "Work"

#### Scenario: Default view
- **WHEN** T is shown in the default view "All notes"
- **THEN** T's backlinks SHALL NOT include "All notes"
