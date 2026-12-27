# agent-memory Specification

## Purpose

What an agent remembers about a vault is kept in the vault itself, as Memory
objects, so a checkout of the vault on any device gives the agent the same
memory.

## Requirements

### Requirement: Memory object

A Memory SHALL be a vault object stored under `vault/<uuid>/` like every
object, with `rdf:type cerbo:AgentMemory` in its `meta.ttl`. It SHALL have a
title, a one-line description, a kind that is one of `user`, `feedback`,
`project` or `reference`, and a Markdown body. The body MAY link to any object
with `cerbo:///<uuid>`; those links SHALL count as links of the memory as they
do for a page (backlinks, outgoing links, the RDF graph). A memory SHALL have
no file outside its own object folder.

#### Scenario: A memory is a file of the vault

- **WHEN** the agent writes a memory titled "Hardware pages go to the Hardware tree"
- **THEN** a new folder `vault/<uuid>/` holds its body and a `meta.ttl` with
  `rdf:type cerbo:AgentMemory`, the title, the description and the kind

#### Scenario: A memory links to a page

- **WHEN** a memory's body contains `[Hardware](cerbo:///<uuid of Hardware>)`
- **THEN** the backlinks of the page Hardware include the memory

#### Scenario: Memories travel with the vault

- **WHEN** the vault is cloned with git on another device and an agent session starts there
- **THEN** the agent gets the same memory index as on the first device

### Requirement: Memory tools

The `cerbo` MCP server SHALL offer `memory_list` (every memory as uuid, title,
description, kind), `memory_read` (one memory with its body),
`memory_create` (a new memory; returns its uuid), `memory_update` (replace the
title, description, kind and body of an existing one given its uuid and the
`version` that `memory_read` returned as `base_version`) and `memory_delete` (move a memory to
the vault trash).

#### Scenario: Updating a memory

- **WHEN** the agent calls `memory_update` with the uuid of an existing memory and a new body
- **THEN** that memory's body is replaced and its uuid, created time and links from other objects stay

### Requirement: Memory write validation

`memory_create` and `memory_update` SHALL refuse a kind outside the four kinds, an empty title, and
a description that spans more than one line, write nothing, and say which.

#### Scenario: Bad kind

- **WHEN** the agent calls `memory_create` with kind `note`
- **THEN** nothing is written and the error names the four kinds

### Requirement: Page tools skip memories

The page tools (`page_list`, `search_text`, `search_semantic`, `page_read`,
`page_update` and the others) SHALL NOT list, return or change memories.

#### Scenario: Pages and memories are apart

- **WHEN** the agent calls `page_list`
- **THEN** no memory is in the answer

### Requirement: Memory changes need no approval

A call of `memory_create`, `memory_update` or `memory_delete` SHALL be applied at once, without
an approval card, when the vault's agent permission is `approve` or `auto`.
Under `read` it SHALL be refused like any other change, and the error SHALL
say that the vault's agent permission does not allow writing. It SHALL change
nothing but the one memory it names. Any other change the agent asks for SHALL
keep its permission as before.

#### Scenario: Approve mode

- **WHEN** the vault's agent permission is `approve` and the agent calls `memory_create`
- **THEN** the memory is written at once and no approval card is shown

#### Scenario: Read mode

- **WHEN** the vault's agent permission is `read` and the agent calls `memory_create`
- **THEN** nothing is written and the error says the vault's agent permission is read-only

### Requirement: Each memory change is its own commit

When the vault has git, every applied `memory_create`, `memory_update` and `memory_delete` SHALL
be committed at once in a commit that holds only that memory's files, with
Cerbo's own message and `Cerbo-*` trailers naming the memory. Other
uncommitted changes of the vault SHALL stay uncommitted. Without git the
change SHALL only be written.

#### Scenario: Commit holds only the memory

- **WHEN** a page has uncommitted edits and the agent writes a memory
- **THEN** a new commit holds the memory's files only, and the page edits are still uncommitted

#### Scenario: Reverting a memory

- **WHEN** the person reverts that commit with git
- **THEN** the memory is as it was before the call

### Requirement: Memory index at session start

When the `cerbo` MCP server starts for an agent session, its instructions SHALL
include the vault's memory index: one line per memory with its title,
description, kind and uuid, grouped by kind, together with when to save and
how to use memory. When the index is longer than a fixed limit, it SHALL be
cut there and SHALL say how many memories were left out and that
`memory_list` lists all of them. A `memory` topic of the `guide` tool SHALL
explain the kinds and what is worth remembering.

#### Scenario: Index in the instructions

- **WHEN** a vault has three memories and an agent session starts
- **THEN** the MCP server's instructions list the three, each with title, description, kind and uuid

#### Scenario: Same index for every agent

- **WHEN** a session starts with OpenCode instead of Claude Code
- **THEN** it gets the same memory index

### Requirement: One memory per vault session

In an agent session started by cerboid, Claude Code's own auto memory SHALL be
off, so the agent neither loads nor writes memory in the agent home.

#### Scenario: No memory in the agent home

- **WHEN** a Claude session in the vault ends
- **THEN** no file was created or changed under the agent home's `.claude/projects/*/memory/`

### Requirement: Memory icon in lists and links

A Memory SHALL be marked with its own icon (the Brain icon used for its sidebar tree row) wherever objects are listed with type icons, including search results and backlink / outgoing-link lists. Activating such an entry SHALL open the memory in the page editor.

#### Scenario: Memory in the links panel
- **WHEN** a memory links to a page and the page's Backlinks list shows that memory
- **THEN** the entry is marked with the Brain icon and clicking it opens the memory in the page editor

#### Scenario: Memory in search results
- **WHEN** the user searches for a memory by title in the object search
- **THEN** the hit shows the Brain icon, the label "Agent memory", and Enter opens the memory in the page editor
