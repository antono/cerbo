## MODIFIED Requirements

### Requirement: Deleting a database

`page_delete` SHALL move a database to the vault trash as it does a page, and
`page_restore` SHALL put it back with its tables.

#### Scenario: Delete and restore

- **WHEN** the agent calls `page_delete` with a database's uuid and then `page_restore` with the same uuid
- **THEN** the database is in `database_list` again with all its tables and rows
