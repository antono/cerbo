# agent-database-tools Specification

## Purpose
Lets an agent working in a vault through the `cerbo` MCP server list, read,
create and change the vault's databases, under the same permission and
approval rules as every other agent change.

## Requirements

### Requirement: Listing databases

The `cerbo` MCP server SHALL offer `database_list`, which returns every
Database object of the vault as its uuid, title, virtual path and the names of
its tables. It SHALL be offered at every agent permission level.

#### Scenario: A vault with one database

- **GIVEN** a vault with the pages "Trip" and "Ideas" and a database "Library" with the table "Books"
- **WHEN** the agent calls `database_list`
- **THEN** it gets one entry: the uuid of "Library", its title, its virtual path and the tables `["Books"]`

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

### Requirement: Creating a database

The server SHALL offer `database_create`, which takes a title and an optional
folder and creates a database with one table, "Table", with one column,
"Name", as the desktop's New database does. It SHALL return the new uuid.

#### Scenario: A new database in a folder

- **WHEN** the agent calls `database_create` with the title "Library" and the folder `home`
- **THEN** a database "Library" with the virtual path `home` and the table "Table" exists, and its uuid is returned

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

### Requirement: Edit validation

`database_edit` SHALL apply the cell, column and table rules of the database
editing spec, write nothing when an edit breaks one, and say which rule.

#### Scenario: A value that does not fit the column

- **GIVEN** the column "Year" of type `number`
- **WHEN** the agent adds a row with "Year" set to `soon`
- **THEN** nothing is written and the error says the column expects a number

#### Scenario: An unknown edit kind

- **WHEN** the agent calls `database_edit` with an edit whose kind the server does not know
- **THEN** the call fails before anything is written and the error lists the known kinds

### Requirement: Database writes are judged like every agent write

`database_create` and `database_edit` SHALL NOT be offered when the vault's
agent permission is `read`, and a call made anyway SHALL be refused. Under
`approve` each call SHALL wait for a person, who sees a summary naming the
database, the table and the change; under `auto` it SHALL apply at once. A temporary database (`database_create` with `temporary: true`) is not part of the vault and SHALL NOT wait for approval. A
database the agent changed SHALL be entered in the agent change log and
credited to the agent in the next commit, as a page is.

#### Scenario: Read-only vault

- **GIVEN** a vault whose agent permission is `read`
- **WHEN** the agent lists its tools
- **THEN** `database_list` and `database_read` are offered and `database_create` and `database_edit` are not

#### Scenario: Approval summary

- **GIVEN** a vault whose agent permission is `approve`
- **WHEN** the agent adds a row to the table "Books" of "Library"
- **THEN** the person is asked to approve a change described as adding a row to "Books" in "Library", and the row is written only after approval

### Requirement: Deleting a database

`page_delete` SHALL move a database to the vault trash as it does a page, and
`page_restore` SHALL put it back with its tables.

#### Scenario: Delete and restore

- **WHEN** the agent calls `page_delete` with a database's uuid and then `page_restore` with the same uuid
- **THEN** the database is in `database_list` again with all its tables and rows
