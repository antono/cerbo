# mcp-tool-naming Specification

## Purpose

TBD - created by archiving change consistent-mcp-tool-names. Update Purpose after archive.

## Requirements

### Requirement: Tool names are object first, from one set of verbs
Every tool of the vault's MCP server SHALL be named `<object>_<verb>` or `<object>_<verb>_<part>`, lowercase with underscores. Verbs SHALL mean: `list` several objects, `read` one whole object, `create` a new object, `update` replace an existing object as a whole, `edit` apply one small edit to an object, `delete` move to the vault trash, `restore` bring back from it, `rename` change the title, `move` change the virtual path. Tools on files outside the vault SHALL use `read` and `write`. No tool SHALL be listed under an old name.

#### Scenario: Page tools
- **WHEN** an agent lists the tools of a vault it may write
- **THEN** the page tools SHALL be `page_list`, `page_read`, `page_create`, `page_update`, `page_rename`, `page_move`, `page_delete`, `page_restore`, `page_add_link`, `page_links` and `page_backlinks`
- **THEN** no tool named `list_pages`, `read_page`, `create_page`, `edit_page`, `link_pages`, `backlinks` or `outgoing_links` SHALL be listed

#### Scenario: Other renamed tools
- **WHEN** an agent lists the tools
- **THEN** it SHALL see `attachment_list`, `trash_list`, `view_read` and `ontology_read`, and not `list_attachments`, `list_trash`, `view_get` or `ontology_types`

#### Scenario: Old name called
- **WHEN** an agent calls `edit_page`
- **THEN** the call SHALL fail as an unknown tool and nothing SHALL be written

### Requirement: Memories are created and updated like pages
The MCP server SHALL offer `memory_create` (title, description, kind, body; returns the uuid) and `memory_update` (memory, title, description, kind, body, base_version), and no `memory_write`. `memory_read` SHALL return the memory's `version`, which changes when its title, description, kind or body changes. `memory_update` with a `base_version` that is not the memory's current version SHALL be refused with a conflict and SHALL leave the memory unchanged. Neither tool SHALL wait for approval, and each SHALL be refused while the agent may only read.

#### Scenario: Update from a fresh read
- **WHEN** an agent reads a memory and calls `memory_update` with its `version` as `base_version`
- **THEN** the memory SHALL hold the new title, description, kind and body

#### Scenario: Memory changed in between
- **WHEN** an agent reads a memory, the person then edits that memory, and the agent calls `memory_update` with the version it read
- **THEN** the update SHALL be refused with a conflict and the person's edit SHALL stay

#### Scenario: Update a page through memory_update
- **WHEN** an agent calls `memory_update` with the uuid of a page that is not a memory
- **THEN** the call SHALL be refused and the page SHALL be unchanged
