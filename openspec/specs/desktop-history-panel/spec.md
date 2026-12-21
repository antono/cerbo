# desktop-history-panel Specification

## Purpose
TBD - created by archiving change history-preview-restore. Update Purpose after archive.

## Requirements

### Requirement: History entries offer Preview and Restore

The History tab SHALL list the commits that changed the open object, newest first, with its uncommitted changes on top. Opening an entry SHALL show the commit's id and description, and the button **Restore**; when the object's type is diffable it SHALL also show **Preview**. It SHALL NOT show a diff inline.

#### Scenario: An opened entry
- **WHEN** the user opens a History entry of a note
- **THEN** the entry SHALL show the commit's description, Preview and Restore, and no diff

#### Scenario: An attachment offers only Restore
- **WHEN** the user opens a History entry of an attachment
- **THEN** the entry SHALL show Restore and no Preview

### Requirement: Preview shows the commit's change in the main area

Preview SHALL show, in the main area in place of the object's editor or viewer, each text file of the object that the commit changed: its text just before the commit (empty when the file did not exist) against the text the commit left, as a word diff — removed text struck through in red, added text in green. With more than one file each SHALL have a heading (a table's name for a database table, else the file name). A file too large to show SHALL be named with a note that it is too large. The bar over it SHALL name the commit and offer "Close diff", which SHALL bring the editor or viewer back. On a phone the panel SHALL close so the diff is seen.

#### Scenario: Preview an edit
- **WHEN** a commit changed a note from "a b c" to "a x c" and the user clicks its Preview
- **THEN** the main area SHALL show "b" struck through in red and "x" in green

#### Scenario: Preview a database change
- **WHEN** a commit changed a cell of the table "Tasks" from "todo" to "done" and the user clicks its Preview
- **THEN** the main area SHALL show a "Tasks" section with "todo" struck through in red and "done" in green

### Requirement: Restore brings a version back as a new commit

Restore SHALL bring back the object as the commit left it — all of its files, its title and its folder — and commit that as a new commit on top of the history, naming only this object; older commits SHALL stay. Edits the editor has not saved yet SHALL be saved first. When the object then has uncommitted changes, a confirmation SHALL say they will be replaced, and Restore SHALL run only on yes. After Restore the object SHALL show its restored content and the History tab SHALL list the new commit first.

#### Scenario: Restore an older version
- **WHEN** the user restores the commit that left a note as "old text" while it now reads "new text" and has no uncommitted changes
- **THEN** the note SHALL read "old text", a new commit SHALL head the History tab, and the commits before it SHALL still be listed

#### Scenario: Restore a database
- **WHEN** the user restores a commit after which a row was added to a database
- **THEN** the database SHALL show the rows it had at that commit, and a new commit SHALL head the History tab

#### Scenario: Uncommitted edits ask first
- **WHEN** the object has uncommitted changes and the user clicks Restore
- **THEN** a confirmation SHALL say the uncommitted changes will be replaced, and cancelling it SHALL change nothing

#### Scenario: Restore on a phone
- **WHEN** the user opens a History entry on a phone-sized window
- **THEN** Preview, Restore and the confirmation's buttons SHALL be on screen
