## MODIFIED Requirements

### Requirement: Integration with new cerbo:// format
The wikilink autocomplete SHALL integrate with the cerbo:// insertion mechanism so selecting from `[[` autocomplete produces cerbo:// links.

#### Scenario: Autocomplete selection produces correct format
- **WHEN** user types `[[` and selects a page from autocomplete
- **THEN** the inserted link is in cerbo:// format: `[Page Name](cerbo:///<uuid>)`
- **AND** NOT in old wikilink format: `[[Page Name]]`

#### Scenario: Transition period (if both formats supported)
- **WHEN** both wikilink and cerbo:// formats are supported in rendering
- **THEN** autocomplete always inserts cerbo:// format (new canonical format)
- **AND** old `[[...]]` links in vault files still render correctly
- **AND** future editing of old links converts them to new format on save (optional future behavior)
