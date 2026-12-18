# Spec Delta

## MODIFIED Requirements

### Requirement: Reading a database

The server SHALL offer `database_read`, which takes a database uuid and
returns its title and, for each table, its name, its `class` when set, its
columns (name, type, for a `ref` column the referenced table, and each of
`multiple`, `unit`, `unit_iri`, `property`, `class` and `options` that is
set, names as written in `schema.toml`), the id of each row and each row's
cells in column order. It SHALL refuse a uuid that is not a database and say
what the object is.

#### Scenario: Rows with their ids

- **GIVEN** the table "Books" with the columns "Name" and "Year" and two rows
- **WHEN** the agent calls `database_read` with the database's uuid
- **THEN** the table "Books" comes back with both columns, both row ids and both rows

#### Scenario: Column meaning

- **GIVEN** column "GPU" of table "Hardware" is an `enum` with `property = "hw:gpu"`, `class = "hw:GPU"` and two options
- **WHEN** the agent calls `database_read`
- **THEN** the column comes back with its type, property, class and both options with their `iri` where set

#### Scenario: Not a database

- **WHEN** the agent calls `database_read` with the uuid of a page
- **THEN** the call fails and the error says the object is a page, not a database

### Requirement: Editing a database

The server SHALL offer `database_edit`, which takes a database uuid and one
edit, the same edits and rules as the desktop grid: add, rename or delete a
table; set a table's class; add, rename, retype or delete a column; change a
column's other attributes; rename an option of an `enum` column; add, update
or delete a row by its id; give a table its row ids. It SHALL return the
database after the edit and, for an added row or table, its id or name.

#### Scenario: Adding a row

- **WHEN** the agent calls `database_edit` with `{"kind": "addRow", "table": "Books", "cells": {"Name": "Dune", "Year": "1965"}}`
- **THEN** the table "Books" has a new row with those cells, and the answer holds its row id and the database as it is now

#### Scenario: Updating one cell

- **WHEN** the agent calls `database_edit` with `{"kind": "updateRow", "table": "Books", "id": "<row id>", "cells": {"Year": "137"}}`
- **THEN** only that row's "Year" changes and every other cell and row stays

#### Scenario: Giving a column a meaning

- **WHEN** the agent calls `database_edit` with `{"kind": "updateColumn", "table": "Hardware", "column": "GPU", "property": "hw:gpu", "class": "hw:GPU"}`
- **THEN** `schema.toml` holds both attributes for "GPU", its other attributes and every cell stay

#### Scenario: Multiple values from an agent

- **WHEN** the agent sets a multiple `enum` cell with `{"Tags": ["gpu", "linux"]}`
- **THEN** the cell holds both values, and a single string with a line break in it is accepted as the same two values
