# desktop-window-toolbar Specification

## Purpose
TBD - created by archiving change.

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
