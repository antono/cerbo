# Spec Delta

## ADDED Requirements

### Requirement: Backlink entries show their type's icon

A backlink or outgoing-link entry for a non-page object SHALL show that type's icon; a Memory entry SHALL show the Brain icon used by its sidebar tree row. Activating a Memory entry SHALL open the memory in the page editor.

#### Scenario: A memory links to the open page
- **WHEN** the open page's Backlinks list includes a Memory
- **THEN** the memory's entry shows the Brain icon and clicking it opens the memory in the page editor
