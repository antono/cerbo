## ADDED Requirements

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
