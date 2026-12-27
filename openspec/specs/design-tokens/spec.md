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

### Requirement: Compact control density

Interactive controls (buttons, inputs, selects, textareas, switches and
toggles) SHALL be one step shorter than before: 32px tall at their default
size and 28px at the small size, with icons and text scaled to match. On a
touch screen, controls SHALL keep at least 44px of height.

#### Scenario: A control in a dialog

- **WHEN** a dialog shows a button, an input or a dropdown at its default size
- **THEN** it is 32px tall, and its icon and text fit inside without clipping

#### Scenario: A control on a phone

- **WHEN** the same dialog is used on a touch screen
- **THEN** the controls are at least 44px tall

### Requirement: Quiet focus ring

A focused widget SHALL show a 2px focus ring in a softened ring color - the
primary color with transparency - instead of a 3px saturated ring. The ring
SHALL be drawn without moving the widget or its neighbors.

#### Scenario: Focusing a button

- **WHEN** a button receives keyboard focus
- **THEN** a 2px soft ring appears around it and the layout does not shift

#### Scenario: A focused input

- **WHEN** an input receives focus
- **THEN** its border and its 2px soft ring show the focus, in both themes

### Requirement: Compact dialog frame

A dialog SHALL use 20px of padding, a 16px gap between its sections and a
12px corner radius, with the same spacing between its header, body and
footer.

#### Scenario: Any dialog

- **WHEN** a dialog opens
- **THEN** its content sits 20px from its edges, its sections are 16px apart and its corners have a 12px radius

### Requirement: One primary action per dialog

A dialog SHALL show at most one filled primary action. Cancel and other
secondary actions SHALL be outline or ghost buttons.

#### Scenario: A dialog with a choice

- **WHEN** a dialog offers a main action and a cancel
- **THEN** only the main action is filled with the primary color and the cancel is outline

### Requirement: Quiet hover and active states

Hover and active states SHALL use the muted surface and border tokens
instead of a saturated fill; the primary color SHALL remain for the focus
ring and the one primary action.

#### Scenario: Hovering a secondary control

- **WHEN** the pointer hovers a secondary button or a dropdown trigger
- **THEN** its background becomes the muted surface, not a blue fill
