# Spec Delta

## ADDED Requirements

### Requirement: Memory icon in lists and links

A Memory SHALL be marked with its own icon (the Brain icon used for its sidebar tree row) wherever objects are listed with type icons, including search results and backlink / outgoing-link lists. Activating such an entry SHALL open the memory in the page editor.

#### Scenario: Memory in the links panel
- **WHEN** a memory links to a page and the page's Backlinks list shows that memory
- **THEN** the entry is marked with the Brain icon and clicking it opens the memory in the page editor

#### Scenario: Memory in search results
- **WHEN** the user searches for a memory by title in the object search
- **THEN** the hit shows the Brain icon, the label "Agent memory", and Enter opens the memory in the page editor
