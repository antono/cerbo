## MODIFIED Requirements

### Requirement: Saving a page never writes to link targets

Saving a page SHALL write only the page's own files. It SHALL NOT create, modify or recreate any other object, including objects its links point to. Links to UUIDs that are not live objects SHALL be reported as broken, and the save SHALL succeed.

#### Scenario: Page adds link to another page
- **WHEN** user saves page A with a new link to `cerbo:///<uuid-b>`
- **THEN** no file of object B SHALL be modified
- **THEN** B's backlinks SHALL include A

#### Scenario: Page removes link to another page
- **WHEN** user saves page A without its former link to B
- **THEN** B's backlinks SHALL NOT include A

#### Scenario: Link to a non-existent object
- **WHEN** user saves a page containing `[B](cerbo:///deadbeef-0000-0000-0000-000000000137)` and no such object exists
- **THEN** no directory SHALL be created under `.cerbo/objects/`
- **THEN** the save SHALL succeed and the link SHALL be reported as broken

#### Scenario: Link to a deleted object does not resurrect it
- **WHEN** object `C` has been deleted and a page still linking to `C` is saved
- **THEN** `.cerbo/objects/C/` SHALL NOT be recreated
- **THEN** `C` SHALL NOT become resolvable
