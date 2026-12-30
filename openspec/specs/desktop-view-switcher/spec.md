# desktop-view-switcher Specification

## Purpose

The control of the desktop sidebar that switches between the views of a vault, and how the active view is kept.

## Requirements

### Requirement: View selector above the tree

The sidebar SHALL show a dropdown above the tree listing "All notes" first and
then every view by title. Choosing an entry SHALL render that view's tree.

#### Scenario: Switching view
- **WHEN** the user opens the dropdown and picks "Berlin trip"
- **THEN** the tree shows the nodes of that view
- **THEN** the dropdown shows "Berlin trip"

### Requirement: Remembered choice

The active view SHALL be remembered per vault in `ui.toml`. When the stored
view no longer exists, the app SHALL fall back to "All notes" and drop the
stored value.

#### Scenario: Restart
- **WHEN** the user closes the app on "Berlin trip" and reopens the vault
- **THEN** "Berlin trip" is active

#### Scenario: View deleted
- **WHEN** the stored view was deleted
- **THEN** "All notes" is active

### Requirement: Editing inside a view

In a view, drag, keyboard and menu reordering SHALL change only that view's
`view.toml`. Dragging a stored row SHALL place it before or after any row,
inside a folder, out of a folder or at the end of the root, in any order,
including moving folders with their contents. A folder SHALL NOT be dropped
inside itself or its own subtree. A page's `virtualPath` and the default
view's `view.toml` (the tree layout, see `vault-tree-view`) SHALL NOT change.
"Add to view" in any object's context menu SHALL add a reference to a chosen
view; it works from any view, including "All notes". "Remove from view"
removes a node and never deletes an object.

#### Scenario: Reordering does not move pages
- **WHEN** the user reorders two pages or folders in a view
- **THEN** both keep their `virtualPath`
- **THEN** "All notes" shows the same tree as before

#### Scenario: Drag a folder to another place
- **WHEN** the user drags the folder "Cities" below the page "Home" in a view
- **THEN** the view shows "Home" before "Cities" with the folder's children still inside

#### Scenario: Drag an object into a folder
- **WHEN** the user drags a canvas row into the folder "Boards" in a view
- **THEN** the canvas becomes a child of "Boards" in that view only

#### Scenario: Remove from view
- **WHEN** the user picks "Remove from view" on a page row
- **THEN** the row disappears from that view and the page still exists

### Requirement: Special rows

A missing object node SHALL render muted with the label "Missing page" and a
"Remove from view" action. A query node whose evaluation failed SHALL render
its error inline. A query node capped at 137 rows SHALL show how many more
exist.

#### Scenario: Missing page row
- **WHEN** a view references a deleted page
- **THEN** the row is muted and offers "Remove from view"

### Requirement: Keyboard behaviour

The flat-row keyboard navigation of `desktop-page-tree` SHALL work in every
view, and next/previous page SHALL follow the active view's visible page rows.

#### Scenario: Next page in a view
- **WHEN** a view is active and the user triggers next page
- **THEN** the page after the current one in that view's order opens

### Requirement: Object actions inside a view

The context menu of an object row in a view SHALL offer the same object
actions as in the default tree (Open, Add to chat context, Copy link, Move
to…, Rename, Add to view for other views and Delete) alongside Move up, Move
down and Remove from view. A missing object SHALL offer only the order and
Remove from view actions.

#### Scenario: Rename from a view
- **WHEN** the user chooses Rename on a canvas row in a view
- **THEN** the canvas title changes and the view row shows the new title

#### Scenario: Add a canvas to another view
- **WHEN** the user chooses "Add to view: Reading" on a canvas row
- **THEN** the canvas appears at the root of the Reading view
