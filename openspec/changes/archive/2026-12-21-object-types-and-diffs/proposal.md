## Why

History's Preview and Restore were built for pages: Restore writes `page.md`
and Preview reads `page.md`, so for a database or an ontology Restore writes
the wrong file and Preview shows nothing. The agent's "Changed" diff has the
same limit. Underneath, Cerbo has no one place that says what object types
exist, which files make each of them and which can be shown as a diff; the UI
calls a note "Page" while the API calls it `Product` (which agents take for
a product record), and a read-only
`Source` type is made only by a CLI import that stores raw HTML.

## What Changes

- **One table of object types in core**: Note, Memory, Database, Ontology, View, Attachment. Each type has its UI label, its
  files and whether it is **diffable** (its files are text a word diff can
  show). Note, Memory, Ontology, View and Database are diffable; Attachment is
  not. The desktop app reads this table from core; it keeps no copy.
- **BREAKING**: the object type `Product` is called `Note` in the API, the
  CLI's JSON and the agent guides. The old names `Product` and `Source` still
  read as `Note`.
- **BREAKING**: the `Source` type and the CLI command `cerbo import <url>`,
  which stored a fetched page's raw HTML as a read-only Source object, are
  removed (an agent with search writes a better note from a web page). A
  `meta.ttl` that still records its class (`schema:WebPage`) is read as a Note. No vault is
  rewritten.
- **History**: a diffable object's entry offers Preview and Restore; any other
  object's entry offers only Restore. Preview shows every text file of the
  object that changed (a database: `schema.toml` and each table's CSV), one
  section per file.
- **Restore brings back all of the object's files** as the commit left them
  (removing files the object did not have then), plus its title and folder, as
  one new commit on top.
- **Agent feed**: an agent's change to any diffable object (a database too)
  carries the texts of its files before and after, and the "Changed" row opens
  the same multi-file diff. Older feeds with page texts still read.
- **Naming**: the UI says **Note** where it said Page for the object (New menu,
  commands, row menus). The vault data and the API keep their names.
- Daemon protocol: `git_page_versions` becomes `git_object_versions`, answering
  per-file texts; `page_changed` events carry `files`.

## Capabilities

### New Capabilities
- `object-types`: the fixed set of object types, their labels, files and the
  diffable flag; how a legacy `Source` reads.

### Modified Capabilities
- `desktop-history-panel`: Preview only for diffable objects; multi-file
  Preview; Restore for every object type.
- `vault-git`: `git_object_versions` replaces `git_page_versions`; Restore
  brings back all files.
- `agent-sessions`: a change to any diffable object carries its files' texts.
- `desktop-agent-panel`: the "Changed" diff works for every diffable object and
  shows several files.
- `object-creation`: the Page kind is called Note.

## Impact

- `core/src/object.rs` (type table, `Source` and `object_import` removed),
  `cli` (`import` command, man page, its test), `core/src/git/show.rs`
  (per-file versions), `core/src/rpc/mod.rs` (protocol 20).
- `cerboid/src/ops.rs` (`git_object_versions`, `git_restore`, `diff_texts`),
  `cerboid/src/server.rs`, `cerboid/src/sessions/mod.rs`.
- `src-tauri` commands `object_types`, `git_object_versions`.
- `src/lib/HistoryPanel.svelte`, `ObjectDiff.svelte`, `stores.svelte.ts`,
  `agent/feed.ts`, `AgentFeed.svelte`, object kinds and labels.
- Tests: core and daemon Rust tests, vitest, desktop and phone e2e.
