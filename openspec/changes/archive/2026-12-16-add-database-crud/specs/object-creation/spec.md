## MODIFIED Requirements

### Requirement: Object kinds
The desktop app SHALL know a fixed set of object kinds, each with a label, an icon and a way to be created. The kinds SHALL be Page, View, Database and Folder. Every place that offers to create something SHALL list the same kinds, in the same order.

#### Scenario: Same kinds everywhere
- **WHEN** the person opens the toolbar's New menu and the Add menu of empty sidebar space
- **THEN** both list Page, View, Database and Folder, in that order

#### Scenario: Database in a folder
- **WHEN** the person chooses New ▸ Database in the row menu of folder `projects/2026`
- **THEN** a database is created with the virtual path `projects/2026`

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
