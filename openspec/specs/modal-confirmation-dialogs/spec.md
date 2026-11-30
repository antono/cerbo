# Modal Confirmation Dialogs

## Purpose
Define the shared interaction model for modal confirmation dialogs.

## Requirements

### Requirement: Shared confirmation dialog pattern
All modal confirmation dialogs MUST use the same surface, spacing, action layout, and focus treatment as the current quit confirmation dialog.

#### Scenario: Same pattern as the quit dialog
- **WHEN** any modal confirmation dialog is shown
- **THEN** its surface, spacing, action layout and focus treatment SHALL match the quit confirmation dialog

### Requirement: Confirmation dialog keyboard behavior
When a modal confirmation dialog is open, only `Arrow` keys, `Enter`, and `Escape` MAY affect the dialog.

#### Scenario: Only dialog keys act
- **WHEN** a modal confirmation dialog is open and the user presses a key other than an `Arrow` key, `Enter` or `Escape`
- **THEN** the dialog SHALL NOT react to it

### Requirement: Confirmation dialog modal isolation
When a modal confirmation dialog is open, the dialog MUST prevent unrelated application hotkeys from triggering.

#### Scenario: Application hotkey while a dialog is open
- **WHEN** a modal confirmation dialog is open and the user presses an application hotkey
- **THEN** the hotkey SHALL NOT trigger

### Requirement: Delete confirmation parity
The delete-page confirmation dialog MUST present the same interaction model as the quit confirmation dialog.

#### Scenario: Delete-page confirmation
- **WHEN** the delete-page confirmation dialog is shown
- **THEN** it SHALL behave like the quit confirmation dialog
