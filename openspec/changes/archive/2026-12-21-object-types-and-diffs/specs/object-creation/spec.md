## MODIFIED Requirements

### Requirement: Object kinds
The desktop app SHALL know a fixed set of object kinds, each with a label, an icon and a way to be created. The kinds SHALL be Note, View, Database and Folder; a kind that makes an object type SHALL take its label from the object type table (spec `object-types`). Every place that offers to create something SHALL list the same kinds, in the same order.

#### Scenario: Same kinds everywhere
- **WHEN** the person opens the toolbar's New menu and the Add menu of empty sidebar space
- **THEN** both list Note, View, Database and Folder, in that order

#### Scenario: Database in a folder
- **WHEN** the person chooses New ▸ Database in the row menu of folder `projects/2026`
- **THEN** a database is created with the virtual path `projects/2026`

### Requirement: New menu
The toolbar's new button SHALL open a New menu that lists every object kind. A folder row's menu SHALL offer New with the kinds that live in the tree (Note, Folder and later kinds), creating the object inside that folder. The empty-sidebar Add menu SHALL offer the same kinds at the root.

#### Scenario: New page inside a folder
- **WHEN** the person chooses New ▸ Note in the row menu of folder `projects/2026`
- **THEN** a note is created with the virtual path `projects/2026`

#### Scenario: View is not offered in a folder
- **WHEN** the person opens New in a folder row's menu
- **THEN** View is not listed

### Requirement: Commands for every kind
The command palette SHALL offer one "New <kind>" command per object kind ("New note" for a note). `Ctrl+N` SHALL keep creating a note.

#### Scenario: New view from the palette
- **WHEN** the person runs "New view" from the command palette
- **THEN** a view is created as by the New menu

#### Scenario: Ctrl+N
- **WHEN** the person presses `Ctrl+N` with a vault open
- **THEN** a note is created and nothing else
