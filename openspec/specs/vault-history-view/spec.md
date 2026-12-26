# vault-history-view Specification

## Purpose

Define the vault history view of the desktop app: a toolbar button that opens, in the main area, the objects changed since the last commit and the vault's commits, newest first, with a diff and a way to discard the changes of each object.

## Requirements

### Requirement: The toolbar opens the vault history

The window toolbar SHALL show a History button next to the git indicator when the open vault is git-backed, and no such button for any other vault. A click SHALL show the vault history in the main area in place of the object's editor or viewer; a second click, the view's Close button or opening any object SHALL bring the editor or viewer back.

#### Scenario: Open and close
- **WHEN** the user clicks the History button while a note is open, then clicks Close
- **THEN** the main area SHALL show the vault history, and after Close the note's editor again

#### Scenario: A vault without git
- **WHEN** the open vault is not git-backed
- **THEN** the toolbar SHALL show no History button

#### Scenario: On a phone
- **WHEN** the window is phone-sized
- **THEN** the History button SHALL be on screen and the vault history SHALL scroll to its end

### Requirement: Uncommitted changes head the vault history

The vault history SHALL list on top every object with uncommitted changes: its type, its title and what changed (created, edited, renamed, moved, trashed, ...). Each object SHALL offer **Discard changes**, except one created since the last commit that already lies in the trash; an object of a diffable type whose text differs from the last commit SHALL also offer **View diff**. Changed vault files that are not objects SHALL be listed by path and change, without buttons. With nothing uncommitted the section SHALL say so. The list SHALL follow the vault: after a save, a commit, a sync or a discard it SHALL show the new state without being reopened.

#### Scenario: An edited note
- **WHEN** a committed note was edited and the user opens the vault history
- **THEN** the note SHALL be listed as edited with View diff and Discard changes

#### Scenario: An attachment
- **WHEN** an attachment was added since the last commit
- **THEN** it SHALL be listed as created with Discard changes and no View diff

#### Scenario: A new object already in the trash
- **WHEN** a note created since the last commit was deleted
- **THEN** it SHALL be listed as created and trashed, without Discard changes

#### Scenario: Nothing to commit
- **WHEN** the vault has no uncommitted changes
- **THEN** the section SHALL say there are no uncommitted changes

#### Scenario: A commit empties the list
- **WHEN** the vault history lists an edited note and the note is committed
- **THEN** the note SHALL leave the uncommitted list and the new commit SHALL head the commits

### Requirement: View diff shows an object's uncommitted change

View diff SHALL show, in the main area, each text file of the object that differs from the last commit: the committed text (empty when the file is new) against the current text, as the word diff of the History tab's Preview, under a bar that names the object and says the change is uncommitted. Edits the editor has not saved yet SHALL be saved first. "Close diff" SHALL bring the vault history back.

#### Scenario: Diff of an edit
- **WHEN** the last commit has a note as "a b c", it now reads "a x c", and the user clicks its View diff
- **THEN** the main area SHALL show "b" struck through in red and "x" in green

#### Scenario: Close diff returns to the history
- **WHEN** the user clicks "Close diff" on a diff opened from the vault history
- **THEN** the main area SHALL show the vault history

### Requirement: Discard changes puts an object back as committed

Discard changes SHALL first ask for confirmation in a dialog that names the object and says what will happen: that its uncommitted changes will be lost for good, or, for an object created since the last commit, that it will go to the trash. Cancel SHALL change nothing. On yes the object SHALL be put back as the last commit has it, no commit SHALL be made, the object SHALL leave the uncommitted list, and an editor or viewer showing it SHALL show the committed content; edits the editor had not saved SHALL be dropped, not written afterwards. A failure SHALL be said in the view and change nothing.

#### Scenario: Discard an edit
- **WHEN** the last commit has a note as "old", it now reads "new", and the user discards its changes and confirms
- **THEN** the note SHALL read "old", SHALL not be listed as uncommitted, and the commits SHALL be the same as before

#### Scenario: Cancel
- **WHEN** the user clicks Discard changes and cancels the confirmation
- **THEN** the note SHALL keep its edits and stay listed

#### Scenario: Discard a new object
- **WHEN** the user discards a note created since the last commit and confirms
- **THEN** the note SHALL be in the vault trash, gone from the tree, and restorable from the trash

#### Scenario: Discard a trashed object
- **WHEN** the user discards the changes of a committed note that was moved to the trash
- **THEN** the note SHALL be back in the tree with its committed content

#### Scenario: The confirmation on a phone
- **WHEN** the confirmation is open on a phone-sized window, also when it is taller than the screen
- **THEN** its buttons SHALL be reachable

### Requirement: Commits are listed newest first

Below the uncommitted changes the vault history SHALL list the commits reachable from HEAD, newest first: the date, the author and the subject of each. It SHALL load 50 at a time and offer "Show more" while there are older ones. A commit made outside Cerbo SHALL be listed like any other. Before the first commit the section SHALL say there are no commits yet.

#### Scenario: Newest on top
- **WHEN** the vault has the commits "first" and then "second"
- **THEN** "second" SHALL be listed above "first"

#### Scenario: More than a page
- **WHEN** the vault has 137 commits
- **THEN** 50 SHALL be listed with "Show more", and clicking it SHALL list 100

### Requirement: An opened commit shows its objects

Opening a commit in the list SHALL show its short id, its description and the objects it changed against its first parent: type, title and what changed. An object of a diffable type whose text the commit changed SHALL offer **Preview**, which SHALL show that change in the main area as the History tab's Preview does, with "Close diff" bringing the vault history back with the same commit open. The title of an object that is still in the vault SHALL open it; an object no longer there SHALL be named without a link. The view SHALL offer no Restore.

#### Scenario: Objects of a commit
- **WHEN** a commit edited the note "Plan" and created the database "Tasks", and the user opens it
- **THEN** the entry SHALL list "Plan" as edited and "Tasks" as created, each with Preview

#### Scenario: Preview from a commit
- **WHEN** the user clicks Preview of "Plan" in that commit and then "Close diff"
- **THEN** the main area SHALL show the commit's change to "Plan", then the vault history with that commit open

#### Scenario: Open an object
- **WHEN** the user clicks the title "Plan" in an opened commit
- **THEN** the note "Plan" SHALL open in its editor

#### Scenario: Opened commit on a phone
- **WHEN** the user opens a commit on a phone-sized window
- **THEN** its objects and their Preview buttons SHALL be on screen or reachable by scrolling
