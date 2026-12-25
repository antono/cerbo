# Design Tokens

## Purpose
Define the shared visual tokens used by modal confirmation dialogs.

## Requirements

### Requirement: Modal confirmation surface tokens
Modal confirmation dialogs MUST use the same surface, border, radius, shadow, and spacing tokens as the current quit confirmation dialog.

#### Scenario: Confirmation dialog surface
- **WHEN** any modal confirmation dialog is shown
- **THEN** its surface, border, radius, shadow and spacing SHALL use the same tokens as the quit confirmation dialog

### Requirement: Modal confirmation action tokens
Modal confirmation dialogs MUST use a consistent action treatment that matches the quit confirmation dialog: a filled danger-colour button to confirm and an outline (ghost) button to cancel.

#### Scenario: Confirmation dialog actions
- **WHEN** a modal confirmation dialog shows its actions
- **THEN** they SHALL use the filled danger and outline treatment of the quit confirmation dialog

### Requirement: Modal confirmation focus state tokens
Focused or selected actions in modal confirmation dialogs MUST use the same visible focus treatment as the quit confirmation dialog.

#### Scenario: Focused action
- **WHEN** an action in a modal confirmation dialog is focused or selected
- **THEN** it SHALL show the same visible focus treatment as in the quit confirmation dialog

### Requirement: Highlighted item tokens
Highlighted or selected list items MUST use a shared highlight token that matches the current left sidebar selection styling.

#### Scenario: Highlighted list item
- **WHEN** a list item is highlighted or selected
- **THEN** it SHALL use the shared highlight token of the left sidebar selection
