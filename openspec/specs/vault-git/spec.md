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
