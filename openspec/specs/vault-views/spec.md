# vault-views Specification

## Purpose

A view is an alternative sidebar tree over the vault's pages, stored in the
vault as an object of type `View`. It never moves or copies a page.

## Requirements

### Requirement: View object

A view SHALL be an object in `vault/<uuid>/` whose `meta.ttl` has the
class `schema:ItemList` and a title, and whose tree is the file `view.toml` in
the same directory. A view SHALL be synced, indexed and trashed like any other
object. A view SHALL NOT appear as a page in `page_list` or in any page tree.

#### Scenario: View is not a page
- **WHEN** the vault has 137 pages and one view
- **THEN** `page_list` returns 137 pages

#### Scenario: Deleting a view
- **WHEN** a view is deleted
- **THEN** its object directory moves to the trash and no page changes

### Requirement: View tree file

`view.toml` SHALL hold an ordered list of nodes. A node is one of:
`folder` (a name and child nodes), `object` (any vault object's UUID; the
older kind `page` SHALL still be accepted) or `query` (a name and a SPARQL
SELECT that binds `?page`). Unknown fields SHALL be rejected. The same object
MAY appear any number of times in one view and in several views. Writes SHALL
be atomic. A file that does not parse SHALL be reported as an error naming the
file and SHALL NOT be overwritten.

#### Scenario: Same page twice
- **WHEN** a view lists page "Home" under folder "Start" and under folder "Today"
- **THEN** both rows render and both open the same page

#### Scenario: Canvas and attachment in a view
- **WHEN** a view references a canvas and an attachment
- **THEN** both rows render with their object icons and open in their viewers or default application

#### Scenario: Broken file is not overwritten
- **WHEN** `view.toml` is invalid TOML
- **AND** an update is requested
- **THEN** the update fails with an error naming the file
- **THEN** the file content is unchanged

### Requirement: Validation on write

Creating or updating a view SHALL fail, writing nothing, when an `object` node
names a UUID that is not an existing vault object, when a `query` node does
not parse as a SPARQL SELECT, when a folder name is empty or contains `/`, or
when the title is empty.

#### Scenario: Unknown page
- **WHEN** a view is created with an `object` node for a UUID no object has
- **THEN** creation fails naming that UUID and no object is created

### Requirement: Default view

The vault SHALL always offer the default view "All notes", the view object
of `vault-tree-view`, listed first whether or not its object exists yet. It
SHALL show every page as the tree of `desktop-page-tree` does (`virtualPath`
and the layout of `vault-tree-layout`). It SHALL NOT be deleted or trashed,
and its nodes SHALL NOT be edited through the view operations.

#### Scenario: Default view cannot be deleted
- **WHEN** deletion of the default view's uuid is requested
- **THEN** it fails with "the default view cannot be deleted" and nothing moves to `trash/`
- **THEN** the default view is still listed first

### Requirement: Dangling page references

When an `object` node names an object that no longer exists, the view SHALL
still read successfully and mark that node as missing. Nothing SHALL rewrite
the view automatically.

#### Scenario: Page deleted after view creation
- **WHEN** a page referenced by a view is deleted
- **THEN** reading the view returns that node flagged missing
- **THEN** the view file is unchanged

#### Scenario: Canvas deleted after view creation
- **WHEN** a canvas referenced by a view is deleted
- **THEN** reading the view returns that node flagged missing
- **THEN** the view file is unchanged

### Requirement: Query nodes

A `query` node SHALL be evaluated read-only with the vault's SPARQL engine
each time the view is read. The page IRIs bound to `?page` become its child
page rows, in result order, capped at 137 rows per node with the total count
reported. A query that fails SHALL fail only that node, with its error text.

#### Scenario: Query returns pages
- **WHEN** a query node matches 3 pages
- **THEN** the node has 3 child page rows

#### Scenario: Query error is local
- **WHEN** one query node has a runtime error
- **THEN** the other nodes of the view still render

### Requirement: Membership triples

A view's `meta.ttl` SHALL record `schema:hasPart` for every object its
`view.toml` references directly (the default view references none and has no
`schema:hasPart` triples), kept in step on every write, so that "which views
contain this object" is a SPARQL query.

#### Scenario: Which views contain a page
- **WHEN** a view references page P
- **THEN** a SPARQL query for `?v schema:hasPart <P>` returns that view

#### Scenario: Which views contain a canvas
- **WHEN** a view references canvas C
- **THEN** a SPARQL query for `?v schema:hasPart <C>` returns that view

### Requirement: Not part of the symlink tree

`cerbo symlink` SHALL ignore views; its tree stays based on `virtualPath`.

#### Scenario: Symlink tree unchanged
- **WHEN** a view exists
- **THEN** `cerbo symlink` produces the same tree as without it
