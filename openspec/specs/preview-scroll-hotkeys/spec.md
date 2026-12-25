# preview-scroll-hotkeys Specification

## Purpose
Keys of preview mode: scroll the preview with `j` and `k`, and step through the sidebar's pages and objects with `J` and `K`.
## Requirements
### Requirement: Preview Scroll Down
The system SHALL allow users to scroll down in preview mode using the `j` key when no input element is focused.

#### Scenario: Scroll down with j key
- **WHEN** the user is in preview mode and not focusing an input element
- **AND** the user presses `j`
- **THEN** the preview viewport SHALL scroll down by 100 pixels

#### Scenario: Tree row focused
- **WHEN** a row of the sidebar tree has focus
- **AND** the user presses `j`
- **THEN** the focus SHALL move to the next row and the preview SHALL NOT scroll

#### Scenario: Scroll down ignored when input focused
- **WHEN** the user is in preview mode and an input or textarea is focused
- **AND** the user presses `j`
- **THEN** the system SHALL NOT scroll (allow normal input behavior)

### Requirement: Preview Scroll Up
The system SHALL allow users to scroll up in preview mode using the `k` key when no input element is focused.

#### Scenario: Scroll up with k key
- **WHEN** the user is in preview mode and not focusing an input element
- **AND** the user presses `k`
- **THEN** the preview viewport SHALL scroll up by 100 pixels

#### Scenario: Scroll up ignored when input focused
- **WHEN** the user is in preview mode and an input or textarea is focused
- **AND** the user presses `k`
- **THEN** the system SHALL NOT scroll (allow normal input behavior)

### Requirement: Sidebar Next Page
The system SHALL allow users to open the next item of the sidebar using the `J` (uppercase) key when a page is open in preview mode and no input element is focused. The items are the sidebar's visible rows that open in Cerbo: pages and objects with a viewer, in tree order, going to the first after the last.

#### Scenario: Navigate to next page with J key
- **WHEN** the user is in preview mode and not focusing an input element
- **AND** the user presses `J` (Shift+j)
- **THEN** the system SHALL open the next such item of the sidebar
- **AND** the row of an opened page SHALL be scrolled into view

#### Scenario: Next page ignored when input focused
- **WHEN** the user is in preview mode and an input or textarea is focused
- **AND** the user presses `J`
- **THEN** the system SHALL NOT navigate (allow normal input behavior)

### Requirement: Sidebar Previous Page
The system SHALL allow users to open the previous item of the sidebar using the `K` (uppercase) key when a page is open in preview mode and no input element is focused. The items are the sidebar's visible rows that open in Cerbo: pages and objects with a viewer, in tree order, going to the last before the first.

#### Scenario: Navigate to previous page with K key
- **WHEN** the user is in preview mode and not focusing an input element
- **AND** the user presses `K` (Shift+k)
- **THEN** the system SHALL open the previous such item of the sidebar
- **AND** the row of an opened page SHALL be scrolled into view

#### Scenario: Previous page ignored when input focused
- **WHEN** the user is in preview mode and an input or textarea is focused
- **AND** the user presses `K`
- **THEN** the system SHALL NOT navigate (allow normal input behavior)
