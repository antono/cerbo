# Application Lifecycle

## Purpose
Manage high-level application events such as startup, shutdown, and critical state transitions.

## Requirements

### Requirement: Secure Application Exit
The system MUST provide a secure way to quit the application via a keyboard shortcut, and via the close button in the app's title bar, both of which include the same confirmation step to prevent accidental data loss or closure. Both SHALL use the same exit path, which saves UI settings and window size before the process ends.

#### Scenario: Quit with confirmation
- **WHEN** the user presses `Ctrl+Q` (Linux/Windows) or `Cmd+Q` (Mac)
- **THEN** a confirmation dialog SHALL appear asking "Are you sure you want to quit?"

#### Scenario: Close button asks for confirmation
- **WHEN** the user clicks the close button in the title bar
- **THEN** the same confirmation dialog SHALL appear
- **WHEN** the user confirms
- **THEN** UI settings and the window size SHALL be saved and the app SHALL exit

#### Scenario: Close cancelled
- **WHEN** the user clicks the close button and then chooses "Cancel"
- **THEN** the app SHALL keep running with nothing changed

### Requirement: Mutual Exclusivity of Actions
To reduce cognitive load and prevent UI interference, the system MUST ensure that only one transient UI element (modal, form, or switcher) is active at any given time.

#### Scenario: Triggering a new action while another is active
- **WHEN** a transient UI element is already active (e.g., Vault Switcher is open)
- **AND** the user triggers a different action (e.g., pressing `Ctrl+P` for Search)
- **THEN** the system SHALL automatically close the currently active element
- **AND** the system SHALL then display the newly requested element

### Requirement: Keyboard Navigable Dialogs
All application-level confirmation dialogs MUST be fully navigable using the keyboard.

#### Scenario: Navigating quit dialog
- **WHEN** the quit confirmation dialog is open
- **THEN** the user SHALL be able to switch between "Cancel" and "Quit" buttons using `Arrow` keys or `Tab`
- **THEN** pressing `Enter` SHALL trigger the currently selected action
- **THEN** pressing `Esc` SHALL dismiss the dialog without quitting

### Requirement: Window size is saved on every close

The app SHALL save the main window's size to `ui.toml` when the window
receives a native close request from the window manager, before the window is
destroyed, as well as on the app's own confirmed quit path. The saved size
SHALL be the window's logical inner size; a maximized or minimized window
SHALL keep the last saved restored size, and missing, non-finite or too-small
sizes SHALL be ignored. The next start SHALL restore the saved size.

#### Scenario: Close from the window manager

- **WHEN** the person resizes the window and closes it with `Alt+F4` or the desktop's close action
- **THEN** `ui.toml` SHALL hold the resized window bounds before the app exits
- **THEN** starting the app again SHALL open the window at that size

#### Scenario: Quit from the app

- **WHEN** the person confirms quitting from the close button or `Ctrl+Q`
- **THEN** the size SHALL be saved as on any other close
