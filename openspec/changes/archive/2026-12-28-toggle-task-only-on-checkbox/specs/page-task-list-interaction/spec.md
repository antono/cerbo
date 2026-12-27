## MODIFIED Requirements

### Requirement: Toggle task list checkbox state in preview
The system SHALL allow the user to toggle a task list checkbox by clicking it in page preview, or with Space while the checkbox has focus. A click on the task item's text or elsewhere on its line SHALL NOT toggle the task.

#### Scenario: Check an unchecked task
- **WHEN** the user clicks an unchecked task list checkbox in preview
- **THEN** the checkbox SHALL become checked
- **AND** the rendered task state SHALL update immediately in the preview

#### Scenario: Uncheck a checked task
- **WHEN** the user clicks a checked task list checkbox in preview
- **THEN** the checkbox SHALL become unchecked
- **AND** the rendered task state SHALL update immediately in the preview

#### Scenario: Click on the item's text
- **WHEN** the user clicks the text of a task list item in preview, or the empty part of its line
- **THEN** the checkbox SHALL keep its state
- **AND** the page's markdown SHALL NOT change

#### Scenario: Toggle from the keyboard
- **WHEN** a task list checkbox in preview has focus and the user presses Space
- **THEN** the task SHALL toggle as with a click on the checkbox
