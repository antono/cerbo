# Application Lifecycle

## Purpose
Manage high-level application events such as startup, shutdown, and critical state transitions.

## Requirements

### Requirement: Secure Application Exit
The system MUST provide a secure way to quit the application via a keyboard shortcut, via the close button in the window toolbar, and via "Quit" in its ⋯ menu, all of which include the same confirmation step to prevent accidental data loss or closure. All SHALL use the same exit path, which saves UI settings and window size before the process ends. When a git-backed vault open in the app has uncommitted changes, the exit path SHALL commit them before the process ends, with the template message and `Cerbo-Trigger: exit`, and without waiting for an agent.

#### Scenario: Quit with confirmation
- **WHEN** the user presses `Ctrl+Q` (Linux/Windows) or `Cmd+Q` (Mac)
- **THEN** a confirmation dialog SHALL appear asking "Are you sure you want to quit?"

#### Scenario: Close button asks for confirmation
- **WHEN** the user clicks the close button in the toolbar
- **THEN** the same confirmation dialog SHALL appear
- **WHEN** the user confirms
- **THEN** UI settings and the window size SHALL be saved and the app SHALL exit

#### Scenario: Close cancelled
- **WHEN** the user clicks the close button and then chooses "Cancel"
- **THEN** the app SHALL keep running with nothing changed

#### Scenario: Quit from the menu
- **WHEN** the user picks "Quit" in the ⋯ menu
- **THEN** the same confirmation dialog SHALL appear

#### Scenario: Quit with uncommitted vault changes
- **WHEN** the user confirms quitting while an open git-backed vault has uncommitted changes
- **THEN** those changes SHALL be committed with `Cerbo-Trigger: exit` before the app exits, and nothing SHALL be pushed

#### Scenario: Exit commit fails
- **WHEN** the exit commit fails, for example because no git identity is set
- **THEN** the app SHALL show the error and offer "Quit anyway" or "Cancel", and the changes SHALL stay uncommitted in the working tree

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

### Requirement: Quit lists unsaved temporary objects

When there are temporary objects that were not saved, the quit confirmation dialog SHALL list them by title and type, say that they will be deleted, and show a "Save to Vault" button beside each one. Saving one SHALL keep the dialog open and mark that row as saved. Objects of a vault other than the open one SHALL be listed with their vault's name. With no temporary objects the dialog SHALL be as before. Confirming SHALL delete the ones not saved; a saved one SHALL be part of the exit commit.

#### Scenario: Two unsaved objects
- **WHEN** the person presses `Ctrl+Q` with the temporary note "Q4 report" and the temporary database "Costs"
- **THEN** the dialog SHALL list both, each with its own "Save to Vault" button, and say that they will be deleted

#### Scenario: Save one and quit
- **WHEN** the person clicks "Save to Vault" beside "Q4 report" and then "Quit"
- **THEN** "Q4 report" SHALL be an object of the vault and "Costs" SHALL be deleted

#### Scenario: Saved row
- **WHEN** the person clicks "Save to Vault" beside "Q4 report"
- **THEN** the dialog SHALL stay open, the row SHALL read as saved and its button SHALL be gone

#### Scenario: Cancel keeps them
- **WHEN** the person chooses "Cancel"
- **THEN** the app SHALL keep running and the unsaved temporary objects SHALL stay

#### Scenario: Nothing temporary
- **WHEN** the person presses `Ctrl+Q` with no temporary object
- **THEN** the dialog SHALL show no list

#### Scenario: Keyboard
- **WHEN** the dialog lists temporary objects
- **THEN** `Tab` SHALL reach each "Save to Vault" button, "Cancel" and "Quit", and `Esc` SHALL dismiss the dialog

#### Scenario: A long list on a phone-sized window
- **WHEN** the dialog lists more objects than fit the window
- **THEN** the list SHALL scroll and "Cancel" and "Quit" SHALL stay reachable
