# agent-attachment-tools Specification

## Purpose

TBD - created by archiving change agent-attachment-tools. Update Purpose after archive.

## Requirements

### Requirement: Attachment tools

The vault's MCP server SHALL offer `attachment_list`, `attachment_read`, `attachment_create`, `attachment_rename`, `attachment_move` and `attachment_delete`. Each tool but `attachment_list` and `attachment_create` SHALL refuse a UUID that is not an Attachment and say what it is not. `attachment_rename`, `attachment_move`, `attachment_delete` and `attachment_create` SHALL be writes: refused when the vault's permission is `read`, approved by the person when it is `approve`.

#### Scenario: Read
- **WHEN** an agent calls `attachment_read` with an attachment's UUID
- **THEN** it SHALL get the title, the media type, the size in bytes, the folder and the path of the stored file

#### Scenario: Not downloaded
- **WHEN** the attachment's bytes were never downloaded from the LFS server
- **THEN** `attachment_read` SHALL say so and SHALL NOT give a path

#### Scenario: Rename
- **WHEN** an agent calls `attachment_rename` with a new title
- **THEN** the attachment's title SHALL change and its stored file SHALL keep its name

#### Scenario: Move
- **WHEN** an agent calls `attachment_move` with the folder `trips/berlin`
- **THEN** the attachment's folder SHALL be `trips/berlin`; without a folder it SHALL be the root

#### Scenario: Delete and restore
- **WHEN** an agent calls `attachment_delete`
- **THEN** the attachment SHALL be in the vault trash, the pages that link to it SHALL be unchanged, and `page_restore` SHALL bring it back

#### Scenario: A page is not an attachment
- **WHEN** an agent calls `attachment_delete` with a page's UUID
- **THEN** the call SHALL be refused and the page SHALL stay

#### Scenario: Read-only vault
- **WHEN** the vault's permission is `read` and an agent calls `attachment_create`
- **THEN** the call SHALL be refused and nothing SHALL be added

### Requirement: Create an attachment

`attachment_create` SHALL take exactly one source, `file` (a path) or `url` (an http or https address), an optional `title` and an optional folder `path`, and SHALL return the new UUID with the markdown that references it (`![title](cerbo:///<uuid>)` for a picture, `[title](cerbo:///<uuid>)` otherwise). It SHALL store a copy; the source SHALL be kept. A source over 256 MiB SHALL be refused.

A `file` among the files sent with the messages of the calling session SHALL need nothing beyond the write permission. Any other `file` SHALL be judged by the vault's host access for reading: a place that is never available SHALL be refused, and a path the person did not allow SHALL wait for the person's approval whatever the vault's permission is.

#### Scenario: A file sent with a message
- **WHEN** the person sent `shot.png` with a message and the agent calls `attachment_create` with the path it was given
- **THEN** the vault SHALL hold a new Attachment titled `shot.png` with the picture's bytes, and the answer SHALL give its UUID and `![shot.png](cerbo:///<uuid>)`

#### Scenario: Title and folder
- **WHEN** the call also gives the title `Berlin map.png` and the path `trips/berlin`
- **THEN** the attachment SHALL have that title and that folder

#### Scenario: From an address
- **WHEN** an agent calls `attachment_create` with `url` `https://example.org/img/photo.png`
- **THEN** the file SHALL be downloaded and stored as the attachment `photo.png`

#### Scenario: A host file the person did not allow
- **WHEN** the vault's permission is `auto` and `file` is outside the vault's allowed host paths
- **THEN** the call SHALL wait for the person's approval, which names the file

#### Scenario: A place that is never available
- **WHEN** `file` is in a place host access never opens
- **THEN** the call SHALL be refused and nothing SHALL be added

#### Scenario: Both sources or none
- **WHEN** the call gives both `file` and `url`, or neither
- **THEN** it SHALL be refused and say that exactly one is needed

#### Scenario: Missing file
- **WHEN** `file` names nothing that exists
- **THEN** the call SHALL be refused, name the path, and nothing SHALL be added
