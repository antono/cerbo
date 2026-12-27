# desktop-backlinks-panel Specification

## Purpose
TBD - created by archiving change adapt-cerbo-desktop-to-new-storage-model. Update Purpose after archive.

## Requirements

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

### Requirement: backlinks_get queries the semantic index

The `backlinks_get` Tauri command SHALL return the backlinks defined by the `backlinks` capability, obtained from the vault's semantic index through `cerbo-core`. It SHALL NOT read `backrefs.ttl` or any per-source `meta.ttl`. When the index is busy or cannot be opened, it SHALL return an error that the panel shows as a non-blocking message instead of the list.

#### Scenario: Backlinks after another device synced a page
- **WHEN** a page linking to the current page arrived through file sync
- **THEN** the panel SHALL list it the next time backlinks are loaded

#### Scenario: Index busy
- **WHEN** the CLI holds the index longer than the retry limit while the user opens a page
- **THEN** the panel SHALL show that backlinks are temporarily unavailable
- **THEN** the page itself SHALL open and be editable

#### Scenario: First open after upgrade
- **WHEN** the user opens a vault that has no index yet
- **THEN** the index SHALL be built and the panel SHALL show a loading state until it is ready

### Requirement: Backlink entries show their type's icon

A backlink or outgoing-link entry for a non-page object SHALL show that type's icon; a Memory entry SHALL show the Brain icon used by its sidebar tree row. Activating a Memory entry SHALL open the memory in the page editor.

#### Scenario: A memory links to the open page
- **WHEN** the open page's Backlinks list includes a Memory
- **THEN** the memory's entry shows the Brain icon and clicking it opens the memory in the page editor
