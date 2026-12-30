# Hotkeys Help

## Purpose
Provide a keyboard shortcuts help view with a discoverable entry point and consistent dismissal behavior.

## Requirements

### Requirement: Hotkeys help entry point
The desktop application MUST open keyboard shortcuts help from the "Keyboard shortcuts" entry of the toolbar's ⋯ menu, from the same command in command mode, and with `F1`. A mobile build, which has no keyboard, MUST NOT offer it.

#### Scenario: Open shortcuts help from the menu
- **WHEN** the user opens the ⋯ menu and chooses "Keyboard shortcuts"
- **THEN** the keyboard shortcuts help SHALL open

#### Scenario: Open shortcuts help with F1
- **WHEN** the user presses `F1`
- **THEN** the keyboard shortcuts help SHALL open

### Requirement: Hotkeys help content
The keyboard shortcuts help MUST include the vault selector shortcut, the panel toggles, the edit/preview toggle and the command mode shortcut.

#### Scenario: Vault selector shortcut listed
- **WHEN** the keyboard shortcuts help is open
- **THEN** it SHALL list the vault selector shortcut

#### Scenario: New shortcuts listed
- **WHEN** the keyboard shortcuts help is open
- **THEN** it SHALL list `Ctrl+O`, `Ctrl+\`, `Ctrl+Shift+\`, `Ctrl+E` and `Ctrl+Shift+P` with their actions

### Requirement: Hotkeys help dismissal
The hotkeys help modal MUST be dismissible with the existing dialog close behavior.

#### Scenario: Dismiss shortcuts help
- **WHEN** the user closes the hotkeys help the way other dialogs are closed
- **THEN** the help SHALL close
