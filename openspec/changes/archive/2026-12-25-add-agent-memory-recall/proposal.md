# Proposal

## Why

An agent only searches for what it remembers to look for. With memories in
the vault (`add-agent-memory-object`) the index at session start lists them,
but when the agent opens a page it does not connect "this page" with "the
rule I saved about it" unless it re-reads the index. Memories that link to
the page they are about can be handed to the agent at the moment it reads
that page: no search, no embeddings, no extra tool call.

## What Changes

- `read_page` answers, besides the page, the memories whose body links to
  that page with `cerbo:///<uuid>`: uuid, title, description and kind of
  each, without their bodies.
- `database_read`, `view_get` and `ontology_types` answer the same
  `memories` list for the database, view or vault ontology read.
- The `memory` guide topic tells the agent to link a memory to the objects it
  is about, so it is recalled there, and to write every vault object a memory
  body mentions as a `cerbo:///<uuid>` link.

## Capabilities

### New Capabilities

- `agent-memory-recall`: memories linked to a page, database, view or vault
  ontology are given to the agent together with the object it reads.

### Modified Capabilities

None.

## Non-goals

- Semantic or text similarity between a page and memories: only explicit
  links count.
- Recall in the desktop UI (the person sees memories through backlinks and
  the tree filter).
- Recall in list and search tools (`search_*`, `list_pages`,
  `database_list`, `view_list`, `ontology_list`) and in `memory_read`.
- Memories linked through a folder or a parent page.

## Impact

- `cerboid` `ops::page_read`, `ops::database_read`, `ops::view_get`,
  `ops::ontology_types`: a `memories` field.
- `cli` MCP: descriptions of those tools, `memory` guide topic, man page.
- Depends on `add-agent-memory-object` (the Memory object and its links).
