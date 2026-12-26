# vault-git Specification

## Purpose
TBD - created by archiving change history-preview-restore. Update Purpose after archive.

## Requirements

### Requirement: Restoring an object from a commit

The daemon SHALL answer `git_restore` for an object and a commit by bringing back the object as the commit left it: its title and folder through the same writes as a person's rename and move, its `page.md` through the page write, and every other file of its folder (except `meta.ttl` and `annotations.ttl`) as stored in the commit, removing files the object has now but did not have then; then it SHALL sync the object's index and commit only that object as a new commit whose body names the restored commit. It SHALL refuse an object the commit does not hold, a detached HEAD and a sync waiting on conflicts, and SHALL make no commit when nothing changed.

#### Scenario: Restore makes a new commit
- **WHEN** `git_restore` restores a page from an older commit
- **THEN** the page SHALL be as that commit left it, a new commit SHALL name only that page, and the older commits SHALL stay in the history

#### Scenario: Restore removes a table added later
- **WHEN** `git_restore` restores a database from a commit before the table "Bugs" was added
- **THEN** `tables/Bugs.csv` SHALL be gone and `schema.toml` SHALL be as in that commit

### Requirement: The status names HEAD

The daemon's `git_status` answer SHALL carry `head`, the id of the commit HEAD is at (null before the first commit), so a client sees a new commit even when the counts of uncommitted changes read the same before and after it.

#### Scenario: A commit outside Cerbo
- **WHEN** a page is edited and committed with git outside Cerbo
- **THEN** the next `git_status` SHALL carry the new commit's id as `head`, and the History tab SHALL list that commit first

### Requirement: An object's versions around a commit

The daemon SHALL answer `git_object_versions` for an object and a commit with `diffable` (the object type's flag) and `files`: for each text file of the object's type whose text differs between the commit's parent and the commit, `path`, `before` and `after` (`""` when the file is absent on that side), in the type's file order. It SHALL read only and need no write permission.

#### Scenario: A file too large
- **WHEN** a commit changed a text file larger than 256 KiB
- **THEN** that file SHALL be listed with `tooLarge: true` and no texts

#### Scenario: An attachment has no files
- **WHEN** `git_object_versions` is asked about an attachment
- **THEN** it SHALL answer `diffable` false and no files

#### Scenario: Versions of a note edit
- **WHEN** a commit changed a note from "a" to "b"
- **THEN** `git_object_versions` SHALL answer one file `page.md` with `before` "a" and `after` "b"

#### Scenario: Versions of a database edit
- **WHEN** a commit changed only the table "Tasks" of a database
- **THEN** `git_object_versions` SHALL answer one file `tables/Tasks.csv`

### Requirement: An object's uncommitted versions

The daemon SHALL answer `git_object_versions` for an object and no commit with `diffable` (the object type's flag) and `files`: for each text file of the object's type whose text in the working tree differs from HEAD, `path`, `before` (the text in HEAD, `""` when HEAD lacks the file or the object) and `after` (the text now, `""` when the file is gone), in the type's file order, under the same size limit as for a commit. A trashed object SHALL be read where it lies in the trash. It SHALL read only and need no write permission.

#### Scenario: An uncommitted edit
- **WHEN** HEAD has a note as "a", the note now reads "b", and `git_object_versions` is asked without a commit
- **THEN** it SHALL answer one file `page.md` with `before` "a" and `after` "b"

#### Scenario: A new object
- **WHEN** a note created since the last commit reads "hello"
- **THEN** it SHALL answer `page.md` with `before` "" and `after` "hello"

#### Scenario: Nothing changed
- **WHEN** the object's files match HEAD
- **THEN** it SHALL answer no files

### Requirement: Discarding an object's uncommitted changes

The daemon SHALL answer `git_discard` for an object by putting it back as HEAD has it, without making a commit:

- an object HEAD holds in the vault: its title and folder through the same writes as a person's rename and move, its `page.md` through the page write, every other file of its folder as stored in HEAD, removing files it has now but HEAD lacks; when it lies in the trash or is gone it SHALL first be brought back to its place;
- an object HEAD does not hold: moved to the vault trash, as a person's delete does;
- an object HEAD holds in the trash: back in the trash as HEAD has it, whether it is now in the vault, changed in the trash or gone.

Then it SHALL sync the object's index. It SHALL answer what it did (`reverted`, `trashed` or `restored`), or that nothing changed when the object already matches HEAD. It SHALL be a person's call only, refused to agents; it SHALL refuse a vault that is not git-backed, an object neither HEAD nor the vault knows, and a sync waiting on conflicts. Other objects and files SHALL NOT be touched.

#### Scenario: Discard an edit
- **WHEN** HEAD has a page as "old", it now reads "new", and `git_discard` is called for it
- **THEN** the page SHALL read "old", `git_status` SHALL no longer list it, and HEAD SHALL be the same commit

#### Scenario: Discard a rename
- **WHEN** a page titled "Plan" in HEAD was renamed to "Plan B" and `git_discard` is called for it
- **THEN** its title SHALL be "Plan" and links to it SHALL read as before the rename

#### Scenario: Discard a table added to a database
- **WHEN** the table "Bugs" was added to a database since the last commit and `git_discard` is called for it
- **THEN** `tables/Bugs.csv` SHALL be gone and `schema.toml` SHALL be as in HEAD

#### Scenario: Discard a new object
- **WHEN** `git_discard` is called for a page created since the last commit
- **THEN** the page SHALL be in the vault trash and the answer SHALL say `trashed`

#### Scenario: Discard a trashed object
- **WHEN** a page HEAD holds was moved to the trash and `git_discard` is called for it
- **THEN** the page SHALL be back in the vault as HEAD has it and the answer SHALL say `restored`

#### Scenario: Only that object
- **WHEN** two pages have uncommitted edits and `git_discard` is called for one
- **THEN** the other SHALL keep its edits and stay in `git_status`

#### Scenario: Refused to an agent
- **WHEN** an agent's connection calls `git_discard`
- **THEN** the daemon SHALL refuse it and change nothing

#### Scenario: Refused during conflicts
- **WHEN** a sync is waiting on conflicts and `git_discard` is called
- **THEN** the daemon SHALL refuse it and change nothing
