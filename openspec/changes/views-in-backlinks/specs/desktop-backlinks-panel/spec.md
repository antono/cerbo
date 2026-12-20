## MODIFIED Requirements

### Requirement: BacklinkEntry carries uuid and title
The frontend type `BacklinkEntry` SHALL have the shape `{ uuid: string; title: string; objectType: string }`. The field `slug` SHALL NOT exist. The Tauri `backlinks_get` command SHALL return `Vec<BacklinkEntry>` (resolved), not `Vec<String>` (raw UUIDs).

#### Scenario: backlinks_get returns resolved entries
- **WHEN** the frontend calls `invoke('backlinks_get', { uuid })`
- **THEN** each entry in the returned array SHALL have a `uuid` field
- **THEN** each entry SHALL have a `title` field taken from the source page's metadata in the semantic index
- **THEN** no entry SHALL have a `slug` field
- **THEN** entries whose source object has no title in the index SHALL be omitted silently

#### Scenario: Empty backlinks
- **WHEN** no other page links to the current page
- **THEN** `backlinks_get` SHALL return an empty array
- **THEN** the panel SHALL display an empty-state message

### Requirement: Backlinks panel navigates by uuid
The frontend backlinks panel SHALL navigate to a source page by calling `openPage(entry.uuid)`. It SHALL NOT use `entry.slug`. A view entry SHALL show the view icon, and a click on it SHALL show that view in the sidebar and keep the open page.

#### Scenario: User clicks a backlink entry
- **WHEN** the user clicks a `BacklinkEntry` in the backlinks panel
- **THEN** `openPage(entry.uuid)` is called
- **THEN** the editor loads the content of the source page identified by that UUID
- **THEN** the backlinks panel updates to show backlinks for the newly opened page

#### Scenario: User clicks a view entry
- **WHEN** the user clicks the backlink entry of the view "Work"
- **THEN** the sidebar SHALL show the view "Work"
- **THEN** the open page SHALL stay open
