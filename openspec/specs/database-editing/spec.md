# database-editing Specification

## Purpose
Lets the person change a database in the app: create, rename and delete its tables and columns, and add, edit and delete its rows, with strict column types and a file form that merges well in the vault's git sync.

## Requirements

### Requirement: New database
A database created in the app SHALL have one table `Table` with one `string` column `Name` and no rows, declared in `schema.toml`, and an empty `tables/Table.csv` holding only its header.

#### Scenario: Files of a new database
- **WHEN** the person creates a database
- **THEN** its folder has `meta.ttl`, `schema.toml` declaring table `Table` with column `Name` of type `string`, and `tables/Table.csv` containing the line `id,Name`

### Requirement: Row ids
Every table that the app writes SHALL have a first column `id` holding a unique, time-ordered id (UUIDv7) per row. The grid and the row form SHALL NOT show the `id` column. A new row SHALL get a new id.

#### Scenario: Id of a new row
- **WHEN** the person adds a row to a table
- **THEN** the row's `id` cell holds a UUIDv7 that no other row of the table has, and the grid shows no `id` column

### Requirement: Ids for a table without them
At the first edit of a table whose file has no `id` column, the app SHALL give every row a new id and keep the rows in their file order. When the file has an `id` column whose values are all non-empty and unique, those values SHALL be kept as the row ids; otherwise the edit SHALL be refused with a message naming the table and the duplicate or empty ids.

#### Scenario: Hand-written table gets ids
- **WHEN** the person edits a cell of `books.csv`, which has the header `title,pages` and three rows
- **THEN** the file's header becomes `id,title,pages`, each of the three rows has a new id, and they stay in their order

#### Scenario: Duplicate ids
- **WHEN** the person edits a table whose `id` column holds `7` twice
- **THEN** nothing is written and the message names the table and the id `7`

### Requirement: Canonical file form
Every write of a table SHALL produce one form: header `id` then the columns in schema order, rows sorted by id, `\n` line ends, RFC 4180 quoting only where a cell needs it, and no raw line break inside a cell (a line break in a value SHALL be written as `\n`). Every write SHALL declare all of the table's columns in `schema.toml`. Writes SHALL be atomic.

#### Scenario: Two devices add rows
- **WHEN** two devices each add a row to the same table and the vault's git sync merges both
- **THEN** the merge has no conflict and the table has both rows

#### Scenario: Line break in a cell
- **WHEN** the person saves the value "first\nsecond" with a real line break in a `string` cell
- **THEN** the row stays on one line of the file and the cell reads back as the same two-line value

### Requirement: Database files in git
In a git-backed vault, `schema.toml` and `tables/*.csv` of a database SHALL be committed as text, not through Git LFS, and the `.gitattributes` rules Cerbo writes SHALL say so. A vault whose `.gitattributes` lacks these rules SHALL get only the missing rules appended.

#### Scenario: Table committed as text
- **WHEN** a database's table is committed in a git-backed vault
- **THEN** the commit holds the CSV text of `tables/<name>.csv`, not an LFS pointer

### Requirement: Tables merge by row in sync
When the vault's sync merges a table changed on both sides, it SHALL merge it row by row by id and cell by cell: a row or cell changed on one side only takes that change, rows added on either side are kept, a row deleted on one side and unchanged on the other is deleted. A cell changed differently on both sides, a deleted row changed on the other side, or a table without ids SHALL stay a text conflict as before.

#### Scenario: Different cells of one row
- **WHEN** one device changes `pages` of a row and another changes its `title`, and sync merges
- **THEN** the row has both changes and there is no conflict

#### Scenario: Same cell on both devices
- **WHEN** both devices change `title` of the same row to different values and sync merges
- **THEN** the table is a text conflict, as any conflicting file

### Requirement: Column types
A cell value SHALL be valid for its column type as follows: `string` any text; `number` a decimal number (optional sign, fraction and exponent); `bool` `true` or `false`; `date` a calendar date `YYYY-MM-DD`; `ref` the id of a row of the column's referenced table; `page` a `cerbo:///<uuid>` link to a page of the vault. An empty cell SHALL be valid for every type.

#### Scenario: Valid and invalid numbers
- **WHEN** the person enters `137`, `-1.5e3` and `abc` into a `number` column
- **THEN** `137` and `-1.5e3` are valid and `abc` is not

#### Scenario: Impossible date
- **WHEN** the person enters `2026-02-30` into a `date` column
- **THEN** the value is not valid

### Requirement: Strict cell edits
Saving a cell, a row form or a new row SHALL be refused when any value it changes is not valid for its column type. The editor SHALL keep the entered value, mark the field and say what the type expects, and nothing SHALL be written.

#### Scenario: Text in a number column
- **WHEN** the person enters `abc` in the `pages` cell of a row and confirms
- **THEN** the file is unchanged, the cell stays in editing with `abc`, and the message says a number is expected

### Requirement: Invalid stored cells
A cell already in a file that is not valid for its column's type SHALL be shown as stored and marked as invalid, with the expected type in its accessible name. Reading and other edits SHALL NOT change it; saving a row SHALL be refused only for values the person changed.

#### Scenario: Hand-edited invalid cell
- **WHEN** `pages` of a row holds `many` in the file and the person edits that row's `title`
- **THEN** the title is saved, `many` stays as it is, and its cell is marked invalid

### Requirement: Rows
The person SHALL be able to add a row (empty, at the end of the grid, its first cell ready to edit), edit any cell of a row, and delete a row after confirming. An edit SHALL apply to the row with that id in the current file; when that row no longer exists the edit SHALL be refused with a message and the grid SHALL reload.

#### Scenario: Add a row
- **WHEN** the person chooses Add row in table `books`
- **THEN** an empty row appears at the end of the grid with its first visible cell in editing

#### Scenario: Row deleted elsewhere
- **WHEN** the person saves a cell of a row that another device has deleted and sync has removed
- **THEN** nothing is written, a message says the row no longer exists, and the grid shows the current rows

### Requirement: Tables
The person SHALL be able to add a table (named "Table 2", "Table 3", ... with one `string` column `Name`), rename a table and delete a table after confirming. A table name SHALL be non-empty, unique in the database, at most 100 characters, and contain no `/`, `\` and no leading `.`. Renaming a table SHALL rename its file and update every `ref` column that points to it. Deleting a table SHALL be refused while a `ref` column of another table points to it, naming that column.

#### Scenario: Rename a referenced table
- **WHEN** the person renames table `authors` to `people` and table `books` has a `ref` column pointing to `authors`
- **THEN** `tables/people.csv` holds the rows, `authors.csv` no longer exists, and the column of `books` points to `people`

#### Scenario: Delete a referenced table
- **WHEN** the person deletes table `authors` and `books.author` is a `ref` column pointing to it
- **THEN** nothing is deleted and the message names `books.author`

### Requirement: Columns
The person SHALL be able to add a column (a name and a type, added last, empty in every row), rename a column, change its type and delete it after confirming. A column name SHALL be non-empty, unique in the table and not `id`. A `ref` column SHALL name a table of the same database.

#### Scenario: Add a date column
- **WHEN** the person adds column `read on` of type `date` to `books`
- **THEN** the grid shows `read on` last, every row's cell is empty, and `schema.toml` declares it with type `date`

#### Scenario: Reserved name
- **WHEN** the person names a new column `id`
- **THEN** the column is not added and the dialog says the name is reserved

### Requirement: Changing a column type
Changing a column's type SHALL be refused while any of its non-empty cells is not valid for the new type; the message SHALL give how many cells do not fit and the first of them. Cells SHALL NOT be converted or cleared by a type change.

#### Scenario: Text column to number
- **WHEN** the person changes `pages` from `string` to `number` and two rows hold `many` and `n/a`
- **THEN** the type stays `string` and the message says 2 cells do not fit, starting with `many`

### Requirement: Ref and page cells
A `ref` cell SHALL be edited by choosing a row of the referenced table, shown by its first visible column, or none. A `page` cell SHALL be edited by choosing a page of the vault, or none. The grid SHALL show such a cell by the chosen row's first visible value or the page's title, and a cell whose row or page no longer exists SHALL be shown as missing.

#### Scenario: Choose an author
- **WHEN** the person edits the `author` cell of a book and chooses the row "Ursula" of `authors`
- **THEN** the cell stores that row's id and the grid shows "Ursula"

#### Scenario: Deleted author
- **WHEN** the row a `ref` cell points to is deleted
- **THEN** the cell keeps the id and the grid shows it as missing

### Requirement: Editing in the grid
On the desktop, a cell SHALL be selected by a click or the arrow keys, start editing on double click, `Enter` or typing, save on `Enter` or `Tab` (Tab moving to the next cell) or when focus leaves, and cancel on `Escape`. A `bool` cell SHALL toggle with a click or `Space`.

#### Scenario: Keyboard edit
- **WHEN** the person selects a `title` cell, presses `Enter`, types "Dune" and presses `Tab`
- **THEN** "Dune" is saved and the next cell of the row is selected

### Requirement: Row form on a phone
On a phone-sized window, a tap on a row SHALL open a form with one labelled field per visible column, Save, Cancel and Delete row; Add row SHALL open the same form for a new row, which is written only on Save. The form's buttons SHALL stay reachable when the form is taller than the screen.

#### Scenario: Edit on a phone
- **WHEN** the person taps a row on a phone, changes `pages` to `412` and taps Save
- **THEN** the row's `pages` is `412` and the form closes

#### Scenario: Cancel a new row
- **WHEN** the person taps Add row on a phone and then Cancel
- **THEN** no row is added to the file
