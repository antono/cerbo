# Spec Delta

## MODIFIED Requirements

### Requirement: Object kinds
The desktop app SHALL know a fixed set of object kinds, each with a label, an icon and a way to be created. The kinds SHALL be Note, View, Database, Canvas and Folder; a kind that makes an object type SHALL take its label from the object type table (spec `object-types`). Every place that offers to create something SHALL list the same kinds, in the same order.

#### Scenario: Same kinds everywhere
- **WHEN** the person opens the toolbar's New menu and the Add menu of empty sidebar space
- **THEN** both list Note, View, Database, Canvas and Folder, in that order

#### Scenario: Database in a folder
- **WHEN** the person chooses New ▸ Database in the row menu of folder `projects/2026`
- **THEN** a database is created with the virtual path `projects/2026`

#### Scenario: Canvas in a folder
- **WHEN** the person chooses New ▸ Canvas in the row menu of folder `projects/2026`
- **THEN** a canvas is created with the virtual path `projects/2026`

## ADDED Requirements

### Requirement: New canvas
Creating a canvas SHALL create an empty canvas titled "Untitled canvas", open it in the canvas viewer and select its title for editing.

#### Scenario: New canvas
- **WHEN** the person chooses New ▸ Canvas
- **THEN** a canvas titled "Untitled canvas" with no cards exists, opens in the canvas viewer, and its title is ready to edit
