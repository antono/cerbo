# Spec Delta

## ADDED Requirements

### Requirement: Search shows the icon of every object type

Each search hit that is not a page SHALL show its type and its own icon. For a type with no creation kind, such as a Memory, the icon SHALL be the same as its sidebar tree row's icon (Brain for a Memory). Activating a Memory hit SHALL open the memory in the page editor.

#### Scenario: Agent memory by title
- **WHEN** the user opens search in a vault with the memory "Trip rule" and types "trip"
- **THEN** "Trip rule" is listed with the type "Agent memory" and its Brain icon, and pressing Enter opens the memory in the page editor
