# Spec Delta

## MODIFIED Requirements

### Requirement: Sidebar renders pages as a tree

The sidebar SHALL render the tree of the active view (see
`desktop-view-switcher`). In the default view "All notes" it SHALL render
pages as before: each segment of a page's `virtualPath` is a folder row, the
page is a leaf under the last segment, pinned folders render even when empty,
and order follows the tree layout (the default view's `view.toml`, see
`vault-tree-view`) then the default name order. In any other
view it SHALL render that view's nodes in file order. Both build the same row
model, so keyboard navigation and drag behave identically.

#### Scenario: Nested pages render as nested rows
- **WHEN** the vault has pages at `notes/rust` ("Ownership"), `notes` ("Index") and at the root ("Home")
- **THEN** the sidebar shows a root leaf "Home" and a folder "notes"
- **THEN** inside "notes" it shows a folder "rust" before the leaf "Index"
- **THEN** inside "rust" it shows the leaf "Ownership"

#### Scenario: An unpinned folder exists only while a page lives under it
- **WHEN** the only page at `drafts` is moved to the root
- **THEN** the folder "drafts" disappears from the sidebar

#### Scenario: Flat vault renders as before
- **WHEN** no page has a `virtualPath`
- **THEN** the sidebar shows only leaf rows at the root, sorted by title, with no folder rows

#### Scenario: Page rows keep their actions
- **WHEN** the user hovers a page row
- **THEN** the Rename, Move and Delete actions are visible
- **THEN** clicking the row opens the page, as in the flat list

#### Scenario: Default view is unchanged
- **WHEN** "All notes" is active
- **THEN** the tree is the same as before views existed

#### Scenario: Other view shows its own structure
- **WHEN** a view with folder "Flights" containing one page is active
- **THEN** the sidebar shows folder "Flights" with that page, regardless of the page's `virtualPath`
