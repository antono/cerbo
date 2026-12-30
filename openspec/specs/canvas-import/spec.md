# canvas-import Specification

## Purpose

Brings Obsidian `.canvas` boards into a Cerbo vault as canvas objects when a
vault is imported, with their links pointing at the imported objects.

## Requirements

### Requirement: Obsidian canvases are imported
`cerbo import-vault` from an Obsidian vault SHALL turn every `.canvas` file into a Canvas object titled with the file's stem, in the virtual folder of its path, keeping its nodes, edges, groups, colours and unknown fields. The report SHALL count imported canvases.

#### Scenario: A board in a folder
- **WHEN** the source has `projects/plan.canvas` with three cards
- **THEN** a canvas "plan" with the virtual path `projects` and three cards exists, and the report counts one canvas

### Requirement: Canvas file cards point at imported objects
A `file` card's vault-relative path SHALL be rewritten to `cerbo:///<uuid>` of the note, attachment or canvas imported from that path, keeping its `subpath`. A card whose file is not in the source SHALL keep its path and be listed in the report as an unresolved link.

#### Scenario: Card of a note
- **WHEN** `plan.canvas` has a card with `file: "notes/Ann.md"` and `notes/Ann.md` is imported
- **THEN** the card is `file: "cerbo:///<uuid of Ann>"`

#### Scenario: Card of a missing file
- **WHEN** a card names `gone.md`, which is not in the source
- **THEN** the card keeps `gone.md` and the report lists it as unresolved

### Requirement: Wikilinks in text cards
Wikilinks in a text card SHALL be rewritten to `cerbo:///` links by the same rules as in notes.

#### Scenario: Wikilink in a card
- **WHEN** a text card says `See [[Ann]]` and the note "Ann" is imported
- **THEN** the card says `See [Ann](cerbo:///<uuid of Ann>)`

### Requirement: Invalid canvas files
A `.canvas` file that is not valid JSON Canvas SHALL NOT stop the import: it SHALL be imported as an attachment and listed in the report with the reason.

#### Scenario: Broken JSON
- **WHEN** the source has `broken.canvas` that is not JSON
- **THEN** the import goes on, `broken.canvas` becomes an attachment, and the report says it could not be read as a canvas
