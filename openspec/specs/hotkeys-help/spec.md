# Hotkeys Help

## Purpose
Provide a keyboard shortcuts help view with a discoverable entry point and consistent dismissal behavior.

## Requirements

### Requirement: Hotkeys help entry point
The application MUST expose a help icon near the theme toggle that opens keyboard shortcuts help.

#### Scenario: Open shortcuts help
- **WHEN** the user activates the help icon next to the theme toggle
- **THEN** the keyboard shortcuts help SHALL open

### Requirement: Hotkeys help content
The keyboard shortcuts help MUST include the vault selector shortcut.

#### Scenario: Vault selector shortcut listed
- **WHEN** the keyboard shortcuts help is open
- **THEN** it SHALL list the vault selector shortcut

### Requirement: Hotkeys help dismissal
The hotkeys help modal MUST be dismissible with the existing dialog close behavior.

#### Scenario: Dismiss shortcuts help
- **WHEN** the user closes the hotkeys help the way other dialogs are closed
- **THEN** the help SHALL close
