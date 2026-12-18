# Spec Delta

## MODIFIED Requirements

### Requirement: Column types
A cell value SHALL be valid for its column type as follows: `string` any text; `number` a decimal number (optional sign, fraction and exponent); `bool` `true` or `false`; `date` a calendar date `YYYY-MM-DD`; `datetime` a date and time `YYYY-MM-DDTHH:MM[:SS[.fff]]` with an optional `Z` or `±HH:MM`; `duration` an ISO 8601 duration such as `PT2H30M` or `P1Y2M10D`; `url` an absolute URL with a scheme; `email` an address `local@domain`; `enum` one of the column's option values; `ref` the id of a row of the column's referenced table; `page` a `cerbo:///<uuid>` link to a page of the vault; `file` a `cerbo:///<uuid>` link to an attachment of the vault. An empty cell SHALL be valid for every type.

#### Scenario: Valid and invalid numbers
- **WHEN** the person enters `137`, `-1.5e3` and `abc` into a `number` column
- **THEN** `137` and `-1.5e3` are valid and `abc` is not

#### Scenario: Impossible date
- **WHEN** the person enters `2026-02-30` into a `date` column
- **THEN** the value is not valid

#### Scenario: Date and time
- **WHEN** the person enters `2026-12-18T09:30`, `2026-12-18T09:30:00+01:00` and `2026-12-18 9:30` into a `datetime` column
- **THEN** the first two are valid and the third is not

#### Scenario: Durations
- **WHEN** the person enters `PT2H30M`, `P1DT12H` and `2 hours` into a `duration` column
- **THEN** the first two are valid and `2 hours` is not

#### Scenario: Value outside the options
- **WHEN** an `enum` column has the options `low` and `high` and the person enters `medium`
- **THEN** the value is not valid

#### Scenario: Page in a file column
- **WHEN** a `file` cell is given the link of a page
- **THEN** the value is not valid and the message says an attachment is expected

### Requirement: Columns
The person SHALL be able to add a column (a name and a type, added last, empty in every row), rename a column, change its type and its other attributes, and delete it after confirming. A column name SHALL be non-empty, unique in the table and not `id`. A `ref` column SHALL name a table of the same database. An `enum` column SHALL have option values that are non-empty, unique and without a line break.

#### Scenario: Add a date column
- **WHEN** the person adds column `read on` of type `date` to `books`
- **THEN** the grid shows `read on` last, every row's cell is empty, and `schema.toml` declares it with type `date`

#### Scenario: Reserved name
- **WHEN** the person names a new column `id`
- **THEN** the column is not added and the dialog says the name is reserved

#### Scenario: Duplicate option
- **WHEN** the person gives an `enum` column the options `low` and `low`
- **THEN** the column is not saved and the dialog names the duplicate option

### Requirement: Changing a column type
Changing a column's type SHALL be refused while any of its non-empty cells is not valid for the new type; the message SHALL give how many cells do not fit and the first of them. Cells SHALL NOT be converted or cleared by a type change. Changing a column to `enum` without options SHALL first make each distinct non-empty value of the column an option, in order of first appearance. Turning `multiple` off SHALL be refused while a cell holds more than one value.

#### Scenario: Text column to number
- **WHEN** the person changes `pages` from `string` to `number` and two rows hold `many` and `n/a`
- **THEN** the type stays `string` and the message says 2 cells do not fit, starting with `many`

#### Scenario: Text column to enum
- **WHEN** the person changes `status` from `string` to `enum` and its cells hold `open`, `done`, `open` and an empty cell
- **THEN** the column is an `enum` with the options `open` and `done`, and no cell changes

#### Scenario: Multiple turned off
- **WHEN** a multiple `page` column has a cell with two pages and the person turns `multiple` off
- **THEN** the column stays multiple and the message names that cell

### Requirement: Ref and page cells
A `ref` cell SHALL be edited by choosing a row of the referenced table, shown by its first visible column, or none. A `page` cell SHALL be edited by choosing a page of the vault, or none; when the column has a `class`, the choice SHALL be among pages of that class or its subclasses, and the picker SHALL offer to create a page of that class with the typed title. A `file` cell SHALL be edited by choosing an attachment of the vault or adding a file as a new attachment, or none. The grid SHALL show such a cell by the chosen row's first visible value, the page's title or the attachment's file name, and a cell whose row or object no longer exists SHALL be shown as missing.

#### Scenario: Choose an author
- **WHEN** the person edits the `author` cell of a book and chooses the row "Ursula" of `authors`
- **THEN** the cell stores that row's id and the grid shows "Ursula"

#### Scenario: Deleted author
- **WHEN** the row a `ref` cell points to is deleted
- **THEN** the cell keeps the id and the grid shows it as missing

#### Scenario: Pages of a class
- **WHEN** the `GPU` column is a `page` column with `class = "hw:GPU"` and the vault has the pages "RTX 4090" (typed `hw:GPU`) and "Berlin" (typed `schema:Place`)
- **THEN** the picker offers "RTX 4090" and not "Berlin"

#### Scenario: Create a page of the class
- **WHEN** the person types "RX 7900 XTX" in the picker of that column and chooses to create it
- **THEN** a page "RX 7900 XTX" with `rdf:type hw:GPU` is created and the cell links it

#### Scenario: Page that lost its class
- **WHEN** a cell links "RTX 4090" and the page's type `hw:GPU` is removed
- **THEN** the cell keeps the link and is marked as not a `hw:GPU`, and the row can still be saved

#### Scenario: Add a file
- **WHEN** the person edits a `file` cell and adds `/photos/case.jpg`
- **THEN** the file becomes a new attachment, the cell links it and the grid shows `case.jpg`

## ADDED Requirements

### Requirement: Multiple values
An `enum`, `ref`, `page` or `file` column with `multiple = true` SHALL hold any number of values in one cell, each on its own line, in the order the person gave them; the cell is valid when every value is valid and no value repeats. The grid SHALL show the values as a list of chips, and the editor SHALL let the person add, remove and reorder them.

#### Scenario: Tags
- **WHEN** the person picks `gpu` and `linux` in a multiple `enum` cell
- **THEN** the cell stores the two values on two lines and the file holds them as `gpu\nlinux` in one row

#### Scenario: Repeated value
- **WHEN** a multiple cell is given `gpu` twice
- **THEN** the value is not valid

### Requirement: Enum cells and options
An `enum` cell SHALL be edited by choosing from the column's options in their order, or none. Renaming an option SHALL rewrite every cell that holds it in the same write; deleting an option SHALL be refused while a cell holds it, naming how many. Options SHALL be reordered and given an `iri` in the column dialog.

#### Scenario: Rename an option
- **WHEN** the person renames the option `RTX4090` to `RTX 4090` and three rows hold it
- **THEN** the three rows hold `RTX 4090` and the column's options list it in the same place

#### Scenario: Delete a used option
- **WHEN** the person deletes the option `low` and two rows hold it
- **THEN** the option stays and the message says 2 cells use it

### Requirement: Number units
A `number` column SHALL accept an optional `unit`, a short symbol the grid and the row form SHALL show after every non-empty value; it SHALL NOT be part of the stored value. Entering a value followed by the column's unit SHALL store the number alone.

#### Scenario: VRAM in GiB
- **WHEN** the `VRAM` column has `unit = "GiB"` and a cell holds `24`
- **THEN** the grid shows `24 GiB` and the file holds `24`

#### Scenario: Unit typed by the person
- **WHEN** the person enters `137 EUR` in a `number` column with `unit = "EUR"`
- **THEN** the cell stores `137`

### Requirement: URL, email, date-time and duration cells
A `url` cell SHALL be shown as a link that opens in the system browser, and an `email` cell as a link that opens a new message. A `datetime` cell SHALL be shown in the person's local time and edited with a date and time picker. A `duration` cell SHALL be shown in words ("2 h 30 min") and SHALL accept `2:30` (hours and minutes) as well as ISO 8601, storing ISO 8601.

#### Scenario: Duration typed as hours and minutes
- **WHEN** the person enters `2:30` in a `duration` cell
- **THEN** the cell stores `PT2H30M` and the grid shows `2 h 30 min`

#### Scenario: Open a URL
- **WHEN** the person clicks the link of a `url` cell holding `https://example.org`
- **THEN** the system browser opens `https://example.org` and the cell is not edited

### Requirement: Column meaning in the column dialog
The column dialog SHALL show, under a collapsed "Meaning" section, the column's `property` and `class`, choosing among the classes and properties of the vault's ontologies or typing a prefixed name; for a `number` column its `unit` and `unit_iri`; for an `enum` column its options with their `iri`. The table's `class` SHALL be set from the table's menu the same way. The dialog's buttons SHALL stay reachable on a phone.

#### Scenario: Give a column a meaning
- **WHEN** the person opens Meaning for column `GPU`, chooses property `hw:gpu` and class `hw:GPU`, and saves
- **THEN** `schema.toml` holds `property = "hw:gpu"` and `class = "hw:GPU"` for `GPU` and no cell changes

#### Scenario: Meaning on a phone
- **WHEN** the column dialog with Meaning open is taller than a phone's screen
- **THEN** its Save and Cancel buttons can still be reached
