## MODIFIED Requirements

### Requirement: Sidebar Next Page
The system SHALL allow users to open the next object of the sidebar tree using the `J` (uppercase) key when no input element is focused. The step order SHALL be the tree's visible rows, and it SHALL include every object Cerbo opens itself: note pages and objects shown in a viewer (canvas, database, ontology, image, PDF). Folders, missing objects and attachments that only open in another app SHALL be skipped. The step SHALL start from the object that is open, also when that object is shown in a viewer.

#### Scenario: Navigate to next page with J key
- **WHEN** the user is in preview mode and not focusing an input element
- **AND** the user presses `J` (Shift+j)
- **THEN** the system SHALL open the next object in the sidebar tree
- **AND** the sidebar focus SHALL move to that object

#### Scenario: J steps onto an object without a page
- **WHEN** the row after the open page is a canvas, database or image attachment
- **AND** the user presses `J`
- **THEN** that object SHALL open in its viewer, and a further `J` SHALL open the row after it

#### Scenario: Next page ignored when input focused
- **WHEN** the user is in preview mode and an input or textarea is focused
- **AND** the user presses `J`
- **THEN** the system SHALL NOT navigate (allow normal input behavior)

### Requirement: Sidebar Previous Page
The system SHALL allow users to open the previous object of the sidebar tree using the `K` (uppercase) key when no input element is focused, over the same objects and from the same starting point as `J`.

#### Scenario: Navigate to previous page with K key
- **WHEN** the user is in preview mode and not focusing an input element
- **AND** the user presses `K` (Shift+k)
- **THEN** the system SHALL open the previous object in the sidebar tree
- **AND** the sidebar focus SHALL move to that object

#### Scenario: Previous page ignored when input focused
- **WHEN** the user is in preview mode and an input or textarea is focused
- **AND** the user presses `K`
- **THEN** the system SHALL NOT navigate (allow normal input behavior)
