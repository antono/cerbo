# Page Task List Interaction

## Purpose
Render and toggle markdown task lists in the page preview.

## Requirements

### Requirement: Render task list items without bullets in preview
The system SHALL render markdown task list items in page preview without list bullets while preserving the list item's text layout.

#### Scenario: Render checked and unchecked task items
- **WHEN** the page preview renders markdown containing task list items
- **THEN** the task list items SHALL be displayed without bullets
- **AND** the checkbox and text SHALL remain aligned on the same line

### Requirement: Render larger task list checkboxes in preview
The system SHALL render task list checkboxes at a larger visual size in preview without changing the line height of the surrounding content.

#### Scenario: Display enlarged checkbox
- **WHEN** the page preview renders a task list item
- **THEN** the checkbox SHALL be visually larger than the default inline checkbox
- **AND** the line height of the list item SHALL remain unchanged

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

### Requirement: Persist task list checkbox state to markdown source
The system SHALL persist task list checkbox state changes back to the page's markdown source.

#### Scenario: Save checkbox toggle to source
- **WHEN** the user toggles a task list checkbox in preview
- **THEN** the underlying markdown content SHALL be updated to reflect the new checked or unchecked state
- **AND** the page SHALL be saved using the existing markdown write path
