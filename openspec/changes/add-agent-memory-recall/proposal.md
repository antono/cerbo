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
- The `memory` guide topic tells the agent to link a memory to the pages it
  is about, so it is recalled there.

## Capabilities

### New Capabilities

- `agent-memory-recall`: memories linked to a page are given to the agent
  together with the page it reads.

### Modified Capabilities

None.

## Non-goals

- Semantic or text similarity between a page and memories: only explicit
  links count.
- Recall in the desktop UI (the person sees memories through backlinks and
  the tree filter).
- Recall in tools other than `read_page` (`search_*`, `list_pages`).
- Memories linked through a folder or a parent page.

## Impact

- `cerboid` `ops::page_read`: a `memories` field.
- `cli` MCP: `read_page` description, `memory` guide topic.
- Depends on `add-agent-memory-object` (the Memory object and its links).
