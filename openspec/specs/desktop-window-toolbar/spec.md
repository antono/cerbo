# desktop-window-toolbar Specification

## Purpose

Defines the single toolbar at the top of the desktop window: the one place where every window, vault, page and panel action is reachable with one click.

## Requirements

### Requirement: Toolbar control order

In a wide window the toolbar SHALL show, from left to right: the vault menu, the page tree toggle, new (+), back, forward, an empty drag area, the search button, the git indicator (git-backed vaults), the right panel toggle, the ⋯ menu, and the close button. A separator SHALL set the close button apart from the other controls. The toolbar SHALL NOT show the open page's path, title or object type.

#### Scenario: Every control present
- **WHEN** a page is open in a window at least 1000px wide
- **THEN** all controls listed above SHALL be visible in that order

#### Scenario: Controls name their hotkey
- **WHEN** the user hovers a toolbar control that has a hotkey
- **THEN** its tooltip SHALL show the action name and the hotkey

#### Scenario: Open page named in the window title
- **WHEN** the page "Index" is open in the vault "Notes"
- **THEN** the toolbar SHALL NOT show "Index", and the window title SHALL be "Index — Notes"

### Requirement: Page path and page menu

The ⋯ menu SHALL start with the page entries while a page is open: Rename (`r`), Move (`m`), Copy link, Reveal in tree, and Delete (`Del`), Delete marked as destructive.

#### Scenario: Rename from the ⋯ menu
- **WHEN** the page "Index" is open and the user opens ⋯ and picks Rename
- **THEN** the Rename dialog SHALL open for "Index"

#### Scenario: No open page
- **WHEN** no page is open
- **THEN** ⋯ SHALL NOT list the page entries

### Requirement: Save state in the toolbar

While the open page has unsaved changes or is being saved, a small dot SHALL appear on the ⋯ button.

#### Scenario: Typing shows the dot
- **WHEN** the user types in the editor
- **THEN** the dot SHALL appear, and it SHALL disappear once the page is saved

### Requirement: Search field

The toolbar SHALL contain a search button with a magnifier icon, in every layout. Its tooltip SHALL read "Search pages or > command" with the hotkey `Ctrl+P`. Clicking it SHALL open page search as defined by `keyboard-shortcuts` and `command-palette`.

#### Scenario: Open search by click
- **WHEN** the user clicks the search button
- **THEN** page search SHALL open with the cursor in its input

### Requirement: Overflow menu

The ⋯ menu SHALL contain the page entries (while a page is open), then, each with its hotkey where one exists: "Show all commands" (the way into command mode without a keyboard), the theme switch (labelled with the theme it switches to), zoom, SPARQL console, New folder, Vault info, Git sign-in, Keyboard shortcuts, About, and Quit. It SHALL NOT list Sync, which the git indicator opens.

#### Scenario: Open SPARQL console by mouse
- **WHEN** the user opens ⋯ and picks "SPARQL console"
- **THEN** the SPARQL console SHALL open

#### Scenario: Commands from a touch screen
- **WHEN** the window is 390px wide and the user taps ⋯, then "Show all commands"
- **THEN** page search SHALL open in command mode with `>` typed

#### Scenario: Theme entry names the target theme
- **WHEN** the dark theme is active and the user opens ⋯
- **THEN** the theme entry SHALL read "Light theme" and show `Ctrl+T`

### Requirement: One toolbar at the top of the window

The window SHALL have exactly one horizontal bar above its content, spanning the full width. The sidebar, the editor and the right panel SHALL have no header bars of their own. The vault name SHALL appear once in the window, in the toolbar.

#### Scenario: No stacked bars
- **WHEN** the user opens the page "Index" in the vault "Notes" in a wide window
- **THEN** the page tree SHALL start directly below the toolbar
- **THEN** the editor content SHALL start directly below the toolbar
- **THEN** "Notes" SHALL be shown once, in the toolbar

### Requirement: Toolbar drags the window

Pressing and moving the pointer on any toolbar area that is not a control SHALL move the window. Double-clicking such an area SHALL toggle maximized and restored. Using a control SHALL NOT start a drag.

#### Scenario: Drag between controls
- **WHEN** the user drags the empty space between the forward button and the search button
- **THEN** the window SHALL follow the pointer

#### Scenario: Clicking a control does not drag
- **WHEN** the user presses and releases on the new (+) button
- **THEN** the New menu SHALL open and the window SHALL NOT move

### Requirement: Vault menu

The vault control SHALL show the Cerbo icon and the active vault name. Clicking it SHALL open the vault selector defined by `vault-selector`. In a narrow window it SHALL be in the tree drawer instead of the toolbar.

#### Scenario: Switch vault from the toolbar
- **WHEN** the user clicks "Notes ▾" and chooses the vault "Work"
- **THEN** "Work" SHALL become the active vault and the toolbar SHALL show "Work"

#### Scenario: No vault yet
- **WHEN** no vault is registered
- **THEN** the vault control SHALL read "Add vault" and clicking it SHALL start the add-vault flow

### Requirement: Panel toggles

The toolbar SHALL have one toggle for the page tree and one for the right panel. Each toggle SHALL look pressed while its panel is shown. Panel visibility SHALL be remembered across restarts. The right panel SHALL have no close button of its own.

#### Scenario: Hide and restore the right panel
- **WHEN** the user clicks the right panel toggle twice
- **THEN** the right panel SHALL hide and then show again

#### Scenario: Hidden tree survives restart
- **WHEN** the user hides the page tree, quits and restarts the app
- **THEN** the page tree SHALL still be hidden

### Requirement: Edit and preview toggle

One button SHALL switch the open page between edit and preview. It SHALL show an eye in edit mode and a pencil in preview mode. It SHALL float at the bottom-right of the editor in every layout and SHALL stay in place while the page scrolls. The window toolbar SHALL have no mode button.

#### Scenario: Toggle mode
- **WHEN** a page is open in preview and the user clicks the toggle
- **THEN** the page SHALL switch to edit mode with the caret restored

### Requirement: Toolbar menus work from the keyboard

The New (+) and ⋯ menus SHALL support the arrow keys and `j`/`k` to move, `Enter` to pick and `Esc` to close. They SHALL follow the one-transient-element rule of `application-lifecycle`.

#### Scenario: Pick with Enter
- **WHEN** the ⋯ menu is open and the user presses ↓ twice and Enter
- **THEN** the third entry's action SHALL run and the menu SHALL close
