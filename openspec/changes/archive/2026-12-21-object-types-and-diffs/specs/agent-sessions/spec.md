## ADDED Requirements

### Requirement: An object change carries its files' texts

When an agent's write to a diffable object is applied, the `page_changed` event of its session SHALL carry `files`: each text file whose text the write changed, with `path`, `before` (empty for a new file) and `after`. The files SHALL be left out for an attachment, for an object moved to the trash, and when the text files are larger than 256 KiB together. Older feeds SHALL still be read.

#### Scenario: An older feed is read
- **WHEN** a feed holds a `page_changed` event with the older `before` / `after` of `page.md` and no `files`
- **THEN** it SHALL be read as one file `page.md` with those texts

#### Scenario: An edit carries before and after
- **WHEN** an agent edits a note whose text is "a b c" to "a x c"
- **THEN** the `page_changed` event SHALL carry one file `page.md` with `before` "a b c" and `after` "a x c"

#### Scenario: A new note starts empty
- **WHEN** an agent creates a note with the text "hello"
- **THEN** the `page_changed` event SHALL carry `page.md` with `before` "" and `after` "hello"

#### Scenario: A database edit carries its table
- **WHEN** an agent adds a row to the table "Tasks" of a database
- **THEN** its `page_changed` event SHALL carry `tables/Tasks.csv` with the table's text before and after

## REMOVED Requirements

### Requirement: A page change carries its texts

**Reason**: replaced by "An object change carries its files' texts", which covers every diffable object and several files.
**Migration**: feeds with `before`/`after` still read as one `page.md` file.
