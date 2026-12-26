## ADDED Requirements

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
