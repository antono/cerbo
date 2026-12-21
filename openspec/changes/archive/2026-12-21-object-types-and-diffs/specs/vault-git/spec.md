## ADDED Requirements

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

## MODIFIED Requirements

### Requirement: Restoring an object from a commit

The daemon SHALL answer `git_restore` for an object and a commit by bringing back the object as the commit left it: its title and folder through the same writes as a person's rename and move, its `page.md` through the page write, and every other file of its folder (except `meta.ttl` and `annotations.ttl`) as stored in the commit, removing files the object has now but did not have then; then it SHALL sync the object's index and commit only that object as a new commit whose body names the restored commit. It SHALL refuse an object the commit does not hold, a detached HEAD and a sync waiting on conflicts, and SHALL make no commit when nothing changed.

#### Scenario: Restore makes a new commit
- **WHEN** `git_restore` restores a page from an older commit
- **THEN** the page SHALL be as that commit left it, a new commit SHALL name only that page, and the older commits SHALL stay in the history

#### Scenario: Restore removes a table added later
- **WHEN** `git_restore` restores a database from a commit before the table "Bugs" was added
- **THEN** `tables/Bugs.csv` SHALL be gone and `schema.toml` SHALL be as in that commit

## REMOVED Requirements

### Requirement: A page's versions around a commit

**Reason**: replaced by "An object's versions around a commit", which covers every diffable type and several files.
**Migration**: clients call `git_object_versions` and read `files` instead of `before`/`after`.
