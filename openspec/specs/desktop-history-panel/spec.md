# desktop-history-panel Specification

## Purpose
TBD - created by archiving change history-preview-restore. Update Purpose after archive.

## Requirements

### Requirement: History entries offer Preview and Restore

The History tab SHALL list the commits that changed the open page, newest first, with uncommitted changes of the page on top. Opening an entry SHALL show the commit's id and description, and the buttons **Preview** and **Restore**; it SHALL NOT show a diff.

#### Scenario: An opened entry
- **WHEN** the user opens a History entry
- **THEN** the entry SHALL show the commit's description, Preview and Restore, and no diff

### Requirement: Preview shows the commit's change in the main area

Preview SHALL show, in the main area in place of the editor, the page's text just before the commit (empty when the commit made the page) against the text the commit left, as a word diff: removed text struck through in red, added text in green. The bar over it SHALL name the commit and offer "Close diff", which SHALL bring the editor back. On a phone the panel SHALL close so the diff is seen.

#### Scenario: Preview an edit
- **WHEN** a commit changed the page from "a b c" to "a x c" and the user clicks its Preview
- **THEN** the main area SHALL show "b" struck through in red and "x" in green

### Requirement: Restore brings a version back as a new commit

Restore SHALL bring back the page as the commit left it — its text, title and folder — and commit that as a new commit on top of the history, naming only this page; older commits SHALL stay. Edits the editor has not saved yet SHALL be saved first. When the page then has uncommitted changes, a confirmation SHALL say they will be replaced, and Restore SHALL run only on yes. After Restore the editor SHALL show the restored text and the History tab SHALL list the new commit first.

#### Scenario: Restore an older version
- **WHEN** the user restores the commit that left the page as "old text" while it now reads "new text" and has no uncommitted changes
- **THEN** the page SHALL read "old text", a new commit SHALL head the History tab, and the commits before it SHALL still be listed

#### Scenario: Uncommitted edits ask first
- **WHEN** the page has uncommitted changes and the user clicks Restore
- **THEN** a confirmation SHALL say the uncommitted changes will be replaced, and cancelling it SHALL change nothing

#### Scenario: Restore on a phone
- **WHEN** the user opens a History entry on a phone-sized window
- **THEN** Preview, Restore and the confirmation's buttons SHALL be on screen
