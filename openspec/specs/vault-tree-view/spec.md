# vault-tree-view Specification

## Purpose

Stores the sidebar layout of the "All notes" default view as a view object, so it is vault data and syncs like any other object.

## Requirements

### Requirement: Default view object
The "All notes" default view SHALL be stored as a view object in `vault/<uuid>/`, where `<uuid>` is the UUIDv5 of the vault id under a fixed Cerbo namespace. Its `meta.ttl` SHALL have the class `schema:ItemList`, the title "All notes" and `cerbo:defaultView true`, and SHALL NOT list pages with `schema:hasPart`. Its `view.toml` SHALL hold `all_pages = true`, a `pinned` array and an `order` table with the meaning of the "Tree layout file" requirement of `vault-tree-layout`.

#### Scenario: Same uuid on every clone
- **WHEN** two clones of one vault each create a folder for the first time
- **THEN** both write the default view to the same `vault/<uuid>/` path

#### Scenario: File content
- **WHEN** the user creates the folder `projects/2026` in a vault with no default view object
- **THEN** `vault/<uuid>/view.toml` contains `all_pages = true` and `pinned = ["projects/2026"]`

### Requirement: Default view file is checked
A default view `view.toml` without `all_pages = true` (missing or `false`) SHALL be reported as an error naming the file, and a layout change SHALL then write nothing.

#### Scenario: Default view file without all_pages
- **WHEN** the default view's `view.toml` has `all_pages = false` and the user creates a folder
- **THEN** it fails with an error naming the file, and the file is unchanged

### Requirement: Default view shows every page
The default view SHALL show every page, placed by its `virtualPath`, with pinned folders added and children ordered by the `order` lists. The layout SHALL NOT hide any page.

#### Scenario: Page not named in any order list
- **WHEN** the vault has 137 pages and the root order list names 2 of them
- **THEN** the default view shows all 137 pages

### Requirement: Written on first layout change
Reading the layout SHALL NOT create the default view object; a missing object SHALL read as an empty layout. The first folder create, order change, folder rename that changes the layout, or folder delete SHALL create the object atomically. A later write that leaves the layout empty SHALL keep the object.

#### Scenario: Read-only vault stays unchanged
- **WHEN** a vault without the default view object is opened and its tree is listed
- **THEN** no file is written under `vault/`

### Requirement: Default view is protected
The view list SHALL return the default view first, with its uuid, whether or not its object exists. Deleting or trashing the default view, or editing its nodes through the view operations, SHALL fail with "the default view cannot be deleted" or "the default view has no nodes", and SHALL write nothing. A `view.toml` with `all_pages = true` that also has `nodes` SHALL be reported as an error naming the file.

#### Scenario: Delete refused
- **WHEN** deletion of the default view's uuid is requested
- **THEN** it fails, nothing moves to `trash/`, and the default view is still listed first

### Requirement: No tree.toml
Cerbo SHALL NOT read or write `tree.toml` except to move it into the default view object. `cerbo migrate` SHALL move `.cerbo/tree.toml` into the default view object. Opening a flat vault that has `<root>/tree.toml` and no default view object SHALL write the object from the file and remove the file. When both exist, the object SHALL win, and the file SHALL be left unchanged with a warning naming it. A `tree.toml` that does not parse SHALL NOT be moved, and the error SHALL name the file.

#### Scenario: Migrate an old vault with a layout
- **WHEN** `cerbo migrate` runs on a vault whose `.cerbo/tree.toml` pins `inbox`
- **THEN** the default view object pins `inbox`
- **THEN** neither `.cerbo/tree.toml` nor `tree.toml` exists

#### Scenario: Flat vault from an earlier build
- **WHEN** a flat vault with `<root>/tree.toml` and no default view object is opened
- **THEN** the default view object holds the file's layout and `<root>/tree.toml` is gone

#### Scenario: Layout is committed
- **WHEN** a git-backed vault gets its first folder and is committed
- **THEN** the commit carries `Cerbo-Object: view <uuid> created "All notes"`

### Requirement: Migrate refuses a root tree.toml
`cerbo migrate` SHALL refuse an old-layout vault that already has `<root>/tree.toml`, naming the file and moving nothing, because the old layout never wrote that file.

#### Scenario: Migrate refuses a tree.toml at the root
- **WHEN** `cerbo migrate` runs on an old-layout vault that has a `<root>/tree.toml`
- **THEN** it fails naming `tree.toml` and nothing is moved
