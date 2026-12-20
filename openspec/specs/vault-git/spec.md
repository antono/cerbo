# vault-git Specification

## Purpose
TBD - created by archiving change history-preview-restore. Update Purpose after archive.

## Requirements

### Requirement: A page's versions around a commit

The daemon SHALL answer `git_page_versions` for an object and a commit with the object's `page.md` text in the commit's parent (`before`, empty when it had none or the commit has no parent) and in the commit (`after`, empty when it had none). It SHALL read only and need no write permission.

#### Scenario: Versions of an edit
- **WHEN** a commit changed a page from "a" to "b"
- **THEN** `git_page_versions` SHALL answer `before` "a" and `after` "b"

### Requirement: Restoring an object from a commit

The daemon SHALL answer `git_restore` for an object and a commit by bringing back the object's text, title and folder as the commit left them, through the same writes as a person's edit, rename and move (so links, the index and the tree follow), and then committing only that object as a new commit whose body names the restored commit. It SHALL refuse an object the commit does not hold, a detached HEAD and a sync waiting on conflicts, and SHALL make no commit when nothing changed.

#### Scenario: Restore makes a new commit
- **WHEN** `git_restore` restores a page from an older commit
- **THEN** the page SHALL be as that commit left it, a new commit SHALL name only that page, and the older commits SHALL stay in the history

### Requirement: The status names HEAD

The daemon's `git_status` answer SHALL carry `head`, the id of the commit HEAD is at (null before the first commit), so a client sees a new commit even when the counts of uncommitted changes read the same before and after it.

#### Scenario: A commit outside Cerbo
- **WHEN** a page is edited and committed with git outside Cerbo
- **THEN** the next `git_status` SHALL carry the new commit's id as `head`, and the History tab SHALL list that commit first
