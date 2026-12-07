# Spec Delta

## MODIFIED Requirements

### Requirement: Secure Application Exit
The system MUST provide a secure way to quit the application via a keyboard shortcut, and via the close button in the app's title bar, both of which include the same confirmation step to prevent accidental data loss or closure. Both SHALL use the same exit path, which saves UI settings and window size before the process ends. When a git-backed vault open in the app has uncommitted changes, the exit path SHALL commit them before the process ends, with the template message and `Cerbo-Trigger: exit`, and without waiting for an agent.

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

#### Scenario: Quit with uncommitted vault changes
- **WHEN** the user confirms quitting while an open git-backed vault has uncommitted changes
- **THEN** those changes SHALL be committed with `Cerbo-Trigger: exit` before the app exits, and nothing SHALL be pushed

#### Scenario: Exit commit fails
- **WHEN** the exit commit fails, for example because no git identity is set
- **THEN** the app SHALL show the error and offer "Quit anyway" or "Cancel", and the changes SHALL stay uncommitted in the working tree
