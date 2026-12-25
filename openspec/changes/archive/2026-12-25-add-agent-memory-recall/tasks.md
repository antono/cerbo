# Tasks

Requires `add-agent-memory-object` implemented first.

## 1. Recall in read_page

- [x] 1.1 `ops::page_read` adds `memories` (uuid, title, description, kind; ordered by title) from Memory objects whose `page.md` links to the page; verify with `cerboid` tests: a linked memory is listed, an unlinked page gets `[]`, a trashed memory is not listed, a memory written just before the read is listed
- [x] 1.2 `read_page` tool description names the `memories` field; the `memory` guide topic and `memory_write` description ask to link a memory to the pages it is about; verify with the guide tests and by reading the tool list of `cerbo mcp`

## 2. Recall for databases, views and ontologies

- [x] 2.1 `ops::database_read`, `ops::view_get` and `ops::ontology_types` add `memories` like `page_read` (ontology: the prefix's vault ontology uuid, `[]` without one); verify with `cerboid` tests: a memory linked to a database, a view and an ontology is listed, a built-in prefix gets `[]`
- [x] 2.2 `database_read`, `view_get` and `ontology_types` descriptions name `memories`; the `memory` guide topic and `memory_write` description ask to link memories to any object they are about and to write every vault object a memory mentions as a `cerbo:///<uuid>` link; man page updated; verify with the guide and skill tests

## Workflow follow-up

- Archive after `add-agent-memory-object` is archived: `openspec archive add-agent-memory-recall`.
