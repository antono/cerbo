# Tasks

Requires `add-agent-memory-object` implemented first.

## 1. Recall in read_page

- [x] 1.1 `ops::page_read` adds `memories` (uuid, title, description, kind; ordered by title) from Memory objects whose `page.md` links to the page; verify with `cerboid` tests: a linked memory is listed, an unlinked page gets `[]`, a trashed memory is not listed, a memory written just before the read is listed
- [x] 1.2 `read_page` tool description names the `memories` field; the `memory` guide topic and `memory_write` description ask to link a memory to the pages it is about; verify with the guide tests and by reading the tool list of `cerbo mcp`

## Workflow follow-up

- Archive after `add-agent-memory-object` is archived: `openspec archive add-agent-memory-recall`.
