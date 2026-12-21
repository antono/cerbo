# object-creation Specification

## Purpose
Lets the person create an object of any kind the app knows (page, view, folder, and later kinds such as databases) from one place, in the same way for every kind.

## Requirements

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

### Requirement: Created without a dialog
Creating an object of any kind except Folder SHALL create it at once, titled "Untitled <kind>" ("Untitled" for a page), and open it with its title selected for editing. Creating a folder SHALL ask for its name.

#### Scenario: New view
- **WHEN** the person chooses New ▸ View
- **THEN** a view titled "Untitled view" with no nodes exists, becomes the active view, and its title is ready to edit

#### Scenario: New database
- **WHEN** the person chooses New ▸ Database
- **THEN** a database titled "Untitled database" exists, opens in the database viewer, and its title is ready to edit

#### Scenario: New folder
- **WHEN** the person chooses New ▸ Folder
- **THEN** the New folder dialog asks for the name, and nothing is created until it is confirmed

### Requirement: Rename and delete a view
The view switcher SHALL offer Rename view and Delete view for the active view. Delete SHALL ask for confirmation and move the view to the trash. The "All notes" default view SHALL offer neither.

#### Scenario: Rename a view
- **WHEN** the person renames the active view "Untitled view" to "Reading"
- **THEN** the view switcher lists "Reading" and the view's title is "Reading"

#### Scenario: Default view
- **WHEN** "All notes" is active
- **THEN** Rename view and Delete view are not offered

### Requirement: New menu on a phone
On a phone-sized window the New menu, every kind in it and the folder name dialog's buttons SHALL be reachable on screen.

#### Scenario: Phone New menu
- **WHEN** the window is phone-sized and the person opens the New menu
- **THEN** every kind in it is on screen and can be chosen
