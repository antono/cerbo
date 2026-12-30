# Keyboard Shortcuts

## Purpose
Provide standard and efficient keyboard-driven navigation and control across the application.

## Requirements

### Requirement: Global Page Search Shortcut
The system MUST provide a global keyboard shortcut to open the page autocomplete/search interface from anywhere in the application.

#### Scenario: Open search via Ctrl+P
- **WHEN** the user presses `Ctrl+P` (Linux/Windows) or `Cmd+P` (Mac)
- **THEN** the Page Autocomplete interface SHALL be displayed and focused

### Requirement: Create Page Shortcut
The system MUST provide a global keyboard shortcut that creates a new page at once, with no dialog, from anywhere in the application.

#### Scenario: Create a page via Ctrl+N
- **WHEN** the user presses `Ctrl+N` (Linux/Windows) or `Cmd+N` (Mac)
- **THEN** any other active dialogs or forms (Search, Vault Switcher) SHALL be automatically closed
- **THEN** an "Untitled" page SHALL be created and opened in Write mode with its title selected

### Requirement: Escape to Close
The system MUST use the `Esc` key as a universal "close" or "cancel" action for all transient UI elements, including modals (Search, Help), forms, the vault switcher, and delete confirmations.

#### Scenario: Close active modal via Esc
- **WHEN** any transient UI element is active (Search modal, Vault Switcher, Rename form, Delete confirmation)
- **AND** the user presses `Esc`
- **THEN** the active element SHALL be closed and focus returned to the previous context

### Requirement: Cross-Platform Key Mapping
The hotkey system MUST automatically map `Ctrl` (Linux/Windows) to `Cmd` (Mac) for all application-level shortcuts to ensure a native experience on all supported platforms.

#### Scenario: Mapping shortcuts on Mac
- **WHEN** the application is running on macOS
- **THEN** all defined `Ctrl` shortcuts MUST be triggered by the `Cmd` key instead

### Requirement: Theme Toggle Shortcut
The system MUST provide a global keyboard shortcut to toggle between Light and Dark themes.

#### Scenario: Toggle theme via Ctrl+T
- **WHEN** the user presses `Ctrl+T` (Linux/Windows) or `Cmd+T` (Mac)
- **THEN** the application theme SHALL toggle (Light to Dark, or Dark to Light)

### Requirement: Interface Zoom Shortcuts
The system MUST provide global keyboard shortcuts that scale the whole
interface, the same actions as Zoom in, Zoom out and Reset zoom in the toolbar
⋯ menu and in command mode. The zoom MUST stay within 50%..200% and MUST be
kept across restarts.

#### Scenario: Zoom in and out
- **WHEN** the user presses `Ctrl+Shift+Plus` (`Cmd+Shift+Plus` on Mac)
- **THEN** the interface SHALL grow to the next zoom level, up to 200%
- **WHEN** the user presses `Ctrl+Shift+Minus` (`Cmd+Shift+Minus` on Mac)
- **THEN** the interface SHALL shrink to the previous zoom level, down to 50%

#### Scenario: Reset zoom
- **WHEN** the user presses `Ctrl+Shift+0` (`Cmd+Shift+0` on Mac)
- **THEN** the interface SHALL return to 100%

### Requirement: Shortcuts Help Shortcut
The system MUST provide a global keyboard shortcut to open the Shortcuts Help modal.

#### Scenario: Open help via F1
- **WHEN** the user presses `F1`
- **THEN** the Shortcuts Help modal SHALL be displayed

### Requirement: Add Vault Shortcut
The system MUST provide a global keyboard shortcut to trigger the "Add Vault" workflow.

#### Scenario: Trigger Add Vault via Ctrl+Shift+O
- **WHEN** the user presses `Ctrl+Shift+O` (Linux/Windows) or `Cmd+Shift+O` (Mac)
- **THEN** the native system directory picker SHALL be displayed for vault selection to add

### Requirement: Vault Selector Shortcut
The system MUST provide a global keyboard shortcut to open the vault selector.

#### Scenario: Open vault selector via Ctrl+O
- **WHEN** the user presses `Ctrl+O` (Linux/Windows) or `Cmd+O` (Mac)
- **THEN** the vault selector SHALL be displayed

### Requirement: Existing Shortcuts Preserved
The keyboard shortcuts list MUST continue to document the existing page search, new page, theme toggle, help, and quit shortcuts.

#### Scenario: Existing shortcuts in help
- **WHEN** the Shortcuts Help modal is opened
- **THEN** it SHALL include shortcuts for page search, new page, theme toggle, help, and quit

### Requirement: Sidebar Navigation Shortcuts
The system MUST provide keyboard shortcuts for efficient navigation within the sidebar, and the shortcuts help MUST list them in the groups "Navigation", "Sidebar tree" and "Preview mode".

#### Scenario: Navigation shortcuts listed in help
- **WHEN** the Shortcuts Help modal is opened
- **THEN** its "Navigation" group SHALL list `Alt+←` and `Alt+→` for back and forward, `J` for "Next page", `K` for "Previous page" and `Tab` for "Cycle pages in sidebar"

#### Scenario: Tree and preview keys listed in help
- **WHEN** the Shortcuts Help modal is opened
- **THEN** its "Sidebar tree" group SHALL list the keys that move between rows (`j`/`↓`, `k`/`↑`), collapse and expand folders (`h`/`←`, `l`/`→`), open a row (`Enter`), move a row (`Alt+↑`, `Alt+↓`), and move, rename and delete (`m`, `r`, `Del`)
- **AND** its "Preview mode" group SHALL list `j`/`↓` for "Scroll down" and `k`/`↑` for "Scroll up", and `i` for starting to write
- **AND** its "Write mode" group SHALL list `Ctrl+B` for bold, `Ctrl+I` for italic and `Esc` for going back to preview

### Requirement: Preview Mode Page Operations
The system MUST provide keyboard shortcuts for common page operations while in "Preview" mode.

#### Scenario: Scroll page in preview mode
- **WHEN** the user is in preview mode and not focusing an input
- **AND** the user presses `j` or `ArrowDown`
- **THEN** the system SHALL scroll the preview viewport down by 100 pixels

#### Scenario: Scroll page up in preview mode
- **WHEN** the user is in preview mode and not focusing an input
- **AND** the user presses `k` or `ArrowUp`
- **THEN** the system SHALL scroll the preview viewport up by 100 pixels

#### Scenario: Navigate to next page with J
- **WHEN** the user is in preview mode and not focusing an input
- **AND** the user presses `J` (uppercase)
- **THEN** the system SHALL open the next item of the sidebar's visible rows that opens in Cerbo (a page, or an object with a viewer), going back to the first after the last

#### Scenario: Navigate to previous page with K
- **WHEN** the user is in preview mode and not focusing an input
- **AND** the user presses `K` (uppercase)
- **THEN** the system SHALL open the previous such item of the sidebar, going to the last before the first

#### Scenario: Trigger rename in preview mode
- **WHEN** the user is in preview mode and not focusing an input
- **AND** the user presses `r`
- **THEN** the system SHALL open the rename dialog for the current page

#### Scenario: Trigger move in preview mode
- **WHEN** the user is in preview mode and not focusing an input
- **AND** the user presses `m`
- **THEN** the system SHALL open the move dialog for the current page

#### Scenario: Trigger delete in preview mode
- **WHEN** the user is in preview mode and not focusing an input
- **AND** the user presses `Delete` or `Backspace`
- **THEN** the system SHALL open the delete confirmation dialog for the current page

### Requirement: Go Back Shortcut
The system MUST provide a keyboard shortcut to navigate back in the history of opened pages and objects. It MUST work when no input or editor has focus and no dialog is open.

#### Scenario: Navigate back via Alt+Left
- **WHEN** the user presses `Alt+Left` (Linux/Windows) or `Option+Left` (Mac) outside the editor and inputs
- **THEN** the system SHALL navigate to the previously viewed page or object
- **AND** the forward history SHALL be preserved for forward navigation

#### Scenario: Back key while typing
- **WHEN** the editor or an input has focus and the user presses `Alt+Left`
- **THEN** the system SHALL NOT navigate

### Requirement: Go Forward Shortcut
The system MUST provide a keyboard shortcut to navigate forward in the history of opened pages and objects. It MUST work when no input or editor has focus and no dialog is open.

#### Scenario: Navigate forward via Alt+Right
- **WHEN** the user presses `Alt+Right` (Linux/Windows) or `Option+Right` (Mac) outside the editor and inputs
- **THEN** the system SHALL navigate to the next page or object in history (if available)
- **AND** the back history SHALL be preserved for back navigation

### Requirement: SPARQL Console Shortcut

The system SHALL open the SPARQL console when the user presses `Ctrl+Shift+E` (Linux/Windows) or `Cmd+Shift+E` (Mac), including while the editor has focus, unless a confirmation modal is open. The shortcuts help SHALL list it.

#### Scenario: Open console via Ctrl+Shift+E
- **WHEN** the user presses `Ctrl+Shift+E` (Linux/Windows) or `Cmd+Shift+E` (Mac)
- **THEN** the SPARQL console SHALL open

#### Scenario: Listed in shortcuts help
- **WHEN** the user opens the shortcuts help
- **THEN** it SHALL list `Ctrl+Shift+E` as "SPARQL console"

### Requirement: Page tree toggle shortcut
The system MUST provide `Ctrl+\` (`Cmd+\` on Mac) to show or hide the page tree, also while the editor has focus.

#### Scenario: Hide the tree from the editor
- **WHEN** the user is typing in the editor and presses `Ctrl+\`
- **THEN** the page tree SHALL hide and the caret SHALL stay where it was

### Requirement: Right panel toggle shortcut
The system MUST provide `Ctrl+Shift+\` (`Cmd+Shift+\` on Mac) to show or hide the right panel, also while the editor has focus.

#### Scenario: Show the right panel
- **WHEN** the right panel is hidden and the user presses `Ctrl+Shift+\`
- **THEN** the right panel SHALL be shown

### Requirement: Edit and preview shortcut
The system MUST provide `Ctrl+E` (`Cmd+E` on Mac) to switch the open page between edit and preview, in both directions. The existing `i` and `Esc` mode keys SHALL keep working.

#### Scenario: Toggle twice
- **WHEN** a page is open in preview and the user presses `Ctrl+E` twice
- **THEN** the page SHALL be in edit mode after the first press and in preview after the second

### Requirement: Command mode shortcut
The system MUST provide `Ctrl+Shift+P` (`Cmd+Shift+P` on Mac) to open page search in command mode, as defined by `command-palette`.

#### Scenario: Open command mode
- **WHEN** the user presses `Ctrl+Shift+P`
- **THEN** page search SHALL open with `>` in its input
