# Spec: Wikilink Autocomplete (Modified)

## Purpose

The `[[` autocomplete of the editor lists the vault's objects, tells them apart by their virtual path, and inserts `cerbo:` links.

## Requirements

### Requirement: Autocomplete displays path information
The wikilink autocomplete (`[[...`) menu SHALL list objects of every type, not only pages, each with its type, its title and its virtual path when it has one, to help users identify objects. An entry without a virtual path SHALL give its UUID as the hover text.

#### Scenario: Path shown alongside the title
- **WHEN** user types `[[` to trigger autocomplete
- **THEN** each entry shows its type and title, and the virtual path when the object is in a folder
- **AND** user can identify the correct object even if several share a title

#### Scenario: Search/filter by name still works
- **WHEN** user types `[[Task` to filter autocomplete
- **THEN** autocomplete shows objects matching "Task" in their title, type or virtual path

#### Scenario: Autocomplete sorting
- **WHEN** user types partial text
- **THEN** objects whose title starts with the text come first, then the other matches, each group in title order

### Requirement: Integration with new cerbo:// format
The wikilink autocomplete SHALL integrate with the cerbo:// insertion mechanism so selecting from `[[` autocomplete produces cerbo:// links.

#### Scenario: Autocomplete selection produces correct format
- **WHEN** user types `[[` and selects an entry from autocomplete
- **THEN** the inserted link is in cerbo:// format: `[Title](cerbo:///<uuid>)`
- **AND** NOT in old wikilink format: `[[Page Name]]`

#### Scenario: Transition period (if both formats supported)
- **WHEN** both wikilink and cerbo:// formats are supported in rendering
- **THEN** autocomplete always inserts cerbo:// format (new canonical format)
- **AND** old `[[...]]` links in vault files still render correctly
- **AND** future editing of old links converts them to new format on save (optional future behavior)
