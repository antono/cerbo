---
name: cerbo-mcp-memory
description: "Use when saving, updating or reading what an agent remembers about a Cerbo vault through the cerbo MCP memory tools: rules and preferences the person gave, project decisions, pointers outside the vault. Examples: \"Remember that tech pages go to Hardware\", \"What do you remember about this vault?\""
---

# Remembering: what you keep about this vault

What you learn about this vault and the person who keeps it is kept in the vault itself, as memories: one memory per fact, with a title, a one-line description, a kind and a short markdown body. They travel with the vault (git), so you remember the same things on every device and in every session. The server's instructions list your memories (title, description, kind, UUID; at most 200) at the start of each session; `memory_list` lists them all and `memory_read` gives one with its body.

## The kinds

- `user`: who the person is, their role, what they know, how they like to work.
- `feedback`: guidance the person gave on how you should work here, both corrections and approaches they confirmed. Say why in the body, so you can judge edge cases.
- `project`: the vault's ongoing work, goals, decisions and constraints that the pages themselves do not say. Write dates as dates (2026-12-17), never "next week".
- `reference`: pointers to places outside the vault (a site, a ticket, a dashboard) and what they are for.

## What is worth remembering

Save what would change how you work next time and that you cannot find again by reading the vault: a rule the person gave ("tech pages go to the Hardware folder"), a preference, a decision and its reason. Do not save what the pages already say, what only mattered in this conversation, or secrets. Before saving, check the list: update the memory that covers the fact rather than adding a second one, and delete one that turned out wrong.

Link a memory to the objects it is about with `[title](cerbo:///<uuid>)` in its body: `page_read`, `database_read`, `canvas_read`, `view_read` and `ontology_read` then return it under `memories` whenever you read such a page, database, canvas, view or ontology, so you are reminded at the right moment without searching, and it shows in those objects' backlinks. Write every other vault object the body mentions (a page, a database, another memory) as such a link too, not as a bare title: a link still finds its object after a rename.

## Changing memories

- `memory_create` creates a memory and returns its UUID. `memory_update` replaces the title, description, kind and body of one (its UUID as `memory`); pass the `version` from `memory_read` as `base_version`, and if the memory changed since, read it again and redo the update. It never waits for the person's approval: it is your own notebook. In a git vault each call is committed on its own, so the person can see and revert every change.
- `memory_delete` moves a memory to the vault trash; `page_restore` brings it back.
- Save a memory when you learn the fact, not at the end: a session may stop at any time. Tell the person in one line what you saved.

Memories are not pages: `page_read`, `page_list`, the searches and the tools that edit, rename, move or delete pages neither show nor change them. Their links still show in backlinks.
