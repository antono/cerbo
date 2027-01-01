# native-desktop-ui Specification

## Purpose

`cerbruno` is a desktop app for Cerbo vaults that draws its own interface natively, without a webview. It is experimental and lives beside `cerbo-desktop`, working on the same vaults.

## Requirements

### Requirement: Lives beside the current desktop app

`cerbruno` SHALL be a separate program from `cerbo-desktop`. Building or running it SHALL NOT change how `cerbo-desktop` builds, starts or behaves, and both SHALL be able to have the same vault open at once.

#### Scenario: Both apps on one vault
- **WHEN** a vault is open in `cerbo-desktop` and the person opens it in `cerbruno`
- **THEN** both SHALL keep running and show the vault's objects

### Requirement: Open a vault

`cerbruno` SHALL open the vault whose folder is given on the command line, and without one the vault last active in Cerbo. When there is none, or the folder is not a vault, it SHALL say so in its window and stay open.

#### Scenario: Vault given
- **WHEN** the person runs `cerbruno --vault <folder>` with a vault folder
- **THEN** the window SHALL show that vault's tree

#### Scenario: Not a vault
- **WHEN** the folder is not a Cerbo vault
- **THEN** the window SHALL show the reason and no tree

### Requirement: Object tree

The sidebar SHALL show the vault's objects in folders, in the order the vault stores. Clicking a folder SHALL open or close it. Clicking a page SHALL open it. Clicking an object that is not a page SHALL show its title and type, and say that it cannot be shown yet.

#### Scenario: Stored order
- **WHEN** the vault stores an order for a folder's children
- **THEN** the tree SHALL list them in that order

#### Scenario: Database
- **WHEN** the person clicks a database
- **THEN** the main area SHALL show its title and type and that it cannot be shown yet

### Requirement: Live preview

An open page SHALL be edited in place, formatted as it is typed: headings, bold, italic, strikethrough, inline code, code blocks, quotes, lists, tasks, links and typed mentions. Markdown syntax SHALL be hidden, except on the lines the caret or selection touches. A code block SHALL show its fences while the caret is inside it.

#### Scenario: Syntax hidden
- **WHEN** a page has the line `Some **bold** text` and the caret is on another line
- **THEN** the line SHALL read "Some bold text" with "bold" in bold

#### Scenario: Caret enters the line
- **WHEN** the caret moves to that line
- **THEN** the line SHALL read `Some **bold** text`

#### Scenario: Syntax inside code
- **WHEN** a code block contains `**not bold**`
- **THEN** it SHALL be shown as written

### Requirement: The text is never rewritten

`cerbruno` SHALL change only the characters the person edits. Opening, showing and closing a page without an edit SHALL NOT write its file.

#### Scenario: Unusual formatting survives
- **WHEN** a page mixes `*` and `-` bullets, has trailing spaces and no final newline, and the person adds one letter
- **THEN** the saved file SHALL differ from the old one by that letter only

### Requirement: Safe saving

An edit SHALL be saved shortly after typing pauses, and before another page opens or the window closes. When the page on disk is no longer the version that was opened, `cerbruno` SHALL NOT overwrite it: it SHALL keep the person's text on screen, say that the page changed elsewhere, and let the person load the other version or keep their own. A failed save SHALL be shown.

#### Scenario: Typing pauses
- **WHEN** the person types and stops
- **THEN** the page SHALL be saved without another action

#### Scenario: Changed elsewhere
- **WHEN** another program changes the page after it was opened, and the person then types in it
- **THEN** the file SHALL keep the other program's text and the window SHALL say that the page changed elsewhere

#### Scenario: Leaving a page
- **WHEN** the person types and opens another page at once
- **THEN** the first page SHALL be saved

### Requirement: Rendering without a display

`cerbruno` SHALL be able to draw its window into an image file without a display server.

#### Scenario: Snapshot
- **WHEN** it is started with `--snap <file>.png`
- **THEN** it SHALL write the image and exit without opening a window
