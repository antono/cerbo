# Object Trash

## Purpose
Define recoverable deletion for vault objects. Deleting a page SHALL move its files aside
rather than destroy them, so that an accidental or mistaken deletion can be recovered from
the vault itself without a backup.

## Requirements

### Requirement: Delete moves objects to trash
Deleting an object SHALL relocate its directory into a trash area inside the vault rather
than removing its contents. The object SHALL no longer appear in page listings, link
resolution, or the materialised symlink tree.

#### Scenario: Delete a page
- **WHEN** the user deletes the page with UUID `<uuid>`
- **THEN** `vault/<uuid>/` SHALL no longer exist
- **THEN** the object's files SHALL exist under `trash/`
- **THEN** `page.md`, `meta.ttl`, and any other files in the object SHALL be preserved byte-for-byte

#### Scenario: Deleted page disappears from listings
- **WHEN** a page has been deleted
- **THEN** it SHALL NOT appear in the page list
- **THEN** it SHALL NOT appear in the materialised symlink tree after the next rebuild

#### Scenario: Deleted page no longer resolves
- **WHEN** a page has been deleted and its UUID is resolved
- **THEN** resolution SHALL report the object as not found

### Requirement: Trash entries are uniquely named and identifiable
Each trash entry SHALL be named so that it identifies the deleted object and does not
collide with any previous or future deletion of the same object.

#### Scenario: Same object deleted, recreated, and deleted again
- **WHEN** an object is deleted, an object with the same UUID is later created, and it is deleted again
- **THEN** both deletions SHALL exist as separate trash entries
- **THEN** neither entry SHALL overwrite the other

#### Scenario: Trash entry identifies its object
- **WHEN** the user inspects a trash entry
- **THEN** the entry name SHALL contain the deleted object's UUID
- **THEN** the entry name SHALL indicate when the deletion occurred

### Requirement: Trash is excluded from all vault operations
The trash area SHALL be treated as outside the live object set. Indexing, page listing, link
resolution, the semantic index, and symlink materialisation SHALL ignore it.

#### Scenario: Reindex ignores trash
- **WHEN** a full vault reindex runs and the trash contains deleted objects
- **THEN** no metadata or index entries SHALL be derived from trash contents
- **THEN** the reindex SHALL NOT report trash entries as problems

#### Scenario: Symlink rebuild ignores trash
- **WHEN** the symlink tree is rebuilt and the trash is non-empty
- **THEN** no symlink SHALL be created for any trashed object
- **THEN** the rebuild SHALL NOT treat the trash directory as unsafe content

#### Scenario: Links to a trashed object are broken, not resurrecting
- **WHEN** a live page still contains a link to a trashed object and that page is saved
- **THEN** the trashed object SHALL NOT be recreated under `vault/`
- **THEN** the link SHALL be reported as broken

### Requirement: Read-only objects cannot be deleted
Deletion SHALL continue to be refused for objects whose type is read-only, and the refusal
SHALL happen before anything is moved.

#### Scenario: Delete a source-type object
- **WHEN** the user attempts to delete an object whose type is read-only
- **THEN** the operation SHALL fail with an error stating the object is read-only
- **THEN** the object SHALL remain in `.cerbo/objects/` unchanged
- **THEN** no trash entry SHALL be created

### Requirement: Trash retention is user-controlled
The system SHALL NOT delete trash entries automatically. Trash SHALL be removable only by
explicit user action, and the vault SHALL remain fully functional while trash is present.

#### Scenario: Trash is never auto-pruned
- **WHEN** the vault is used normally over many sessions with trash present
- **THEN** no trash entry SHALL be removed without an explicit user request

#### Scenario: Trash is committed
- **WHEN** a vault is initialised
- **THEN** its ignore rules SHALL NOT exclude `trash/`, which is vault data and is committed in a git-backed vault

### Requirement: The trash list names each object's type

The daemon's `trash_list` answer SHALL carry, for each entry, the object's `kind` (its type, as `git_status` names it) and `entry` (the trash entry's name) besides `uuid`, `title` and `deleted`, for objects of every type, newest first.

#### Scenario: A trashed database
- **WHEN** a database titled "Tasks" is in the trash and `trash_list` is called
- **THEN** its entry SHALL carry `kind` "database" and `title` "Tasks"

### Requirement: Emptying the trash

The daemon SHALL answer `trash_empty` by removing every entry of the vault trash with all its files and answering how many it removed (`{"removed": n}`; 0 for an empty trash). It SHALL be a person's call only, refused to agents at every level, and SHALL be the only way Cerbo removes trash entries: nothing SHALL prune the trash on its own. Live objects, the index and the commits of a git-backed vault SHALL NOT be touched; in a git-backed vault the removed objects SHALL then show in `git_status` as deleted until committed. It SHALL refuse while a sync is waiting on conflicts. Files in the trash area that are not trash entries SHALL be left alone.

#### Scenario: Empty a trash of three
- **WHEN** the trash holds 3 objects and `trash_empty` is called
- **THEN** it SHALL answer `removed` 3 and `trash_list` SHALL answer an empty list

#### Scenario: Live objects stay
- **WHEN** `trash_empty` runs in a vault with live pages
- **THEN** every live page SHALL read as before

#### Scenario: Refused to an agent
- **WHEN** an agent's connection calls `trash_empty`
- **THEN** the daemon SHALL refuse it and the trash SHALL be unchanged

#### Scenario: A git-backed vault
- **WHEN** a committed page is in the trash and `trash_empty` is called
- **THEN** `git_status` SHALL list the page as deleted and the commits SHALL be the same as before

### Requirement: Restore from trash

A page that was moved to the trash SHALL be restorable by its UUID: the newest trash entry of that UUID SHALL be moved back unchanged, byte for byte, and the semantic index SHALL be updated. Restoring SHALL be refused, and nothing moved, when an object with that UUID is live or the trash holds no entry for it. Restoring SHALL NOT remove any other trash entry; emptying the trash stays the user's call.

#### Scenario: Restore
- **WHEN** a page was deleted and is restored by its UUID
- **THEN** its files SHALL be back at the object's place, identical to what was deleted, and the trash entry SHALL be gone

#### Scenario: Newest wins
- **WHEN** the trash holds two entries for one UUID
- **THEN** the newer SHALL be restored and the older SHALL stay in the trash

#### Scenario: Live object
- **WHEN** an object with the UUID exists
- **THEN** restoring SHALL fail with a message saying so and change nothing
