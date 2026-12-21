## Context

Objects live in `vault/<uuid>/`; `meta.ttl` names the type. Today the types
were `ObjectType::{Product, Source, Attachment, Ontology, View, Database,
Memory}` with no description of their files; agents and people alike found
`Product` a confusing name for a note. History and the agent diff read
and write `page.md` only.

## Decisions

### D1. The type table lives in core

`ObjectType` gets `label()`, `plural()`, `text_files(files)` and `diffable()`:

| Type | Stored as | Label | Text files diffed | Diffable |
|---|---|---|---|---|
| Note | `schema:NoteDigitalDocument` | Note | `page.md` | yes |
| Memory | `cerbo:AgentMemory` | Agent memory | `page.md` | yes |
| Database | `schema:Dataset` | Database | `schema.toml`, `tables/*.csv` (by name) | yes |
| Ontology | `schema:DefinedTermSet` | Ontology | `ontology.ttl` | yes |
| View | `schema:ItemList` | View | `view.toml` | yes |
| Attachment | `schema:MediaObject` | Attachment | — | no |

`diffable()` is true when the type has text files. `ObjectType::all()` lists
them in this order. A Tauri command `object_types` returns the table
(`{ type, label, plural, diffable }`), and the desktop app loads it once; the
object-kind plugins keep only UI concerns (icon, order, create).

Alternative: a `diffable` flag in each frontend kind plugin. Rejected: two
tables would drift, and the daemon needs the same answer for the agent feed.

### D2. `Product` is renamed `Note`; `Source` is read as a Note

The enum value `Product` becomes `Note`, in Rust and in JSON, so the API, the
CLI's `--json` output and the agent guides say what the object is. `Source`
(stored as `schema:WebPage`) is removed from the enum. Its class reads as
`Note`, and the old JSON names `"Product"` and `"Source"` deserialize as
`Note`, so an old vault, index, feed or saved tree filter reads with no
migration and is not rewritten. The RPC protocol version goes up (20).

Alternative: keep `Product` in the API and say Note only in the UI. Rejected:
agents read the API's JSON and took notes for product records.

### D3. Versions per file

`git_object_versions(commit, uuid)` answers
`{ diffable, files: [{ path, before, after }] }` for the object's text files in
the commit's parent and in the commit, keeping only files whose text differs,
in table order. A file absent on one side is `""`. Not diffable: `files` is
empty. Each text larger than 256 KiB is left out of the answer (the file is
listed with `tooLarge: true` and no texts).

### D4. Restore writes the whole object folder

`git_restore` reads every file under `vault/<uuid>/` in the commit. Title and
folder go through rename and move (links, symlinks and the tree follow);
`page.md` through the page write (annotations follow); every other file except
`meta.ttl` and `annotations.ttl` is written as stored, and files the object has
now but did not have then are removed (same exceptions). Then the object's
index is synced and only this object is committed, as today. Binary files
(attachments) restore the same way.

### D5. Agent feed carries files

`SessionEventBody::PageChanged` gains `files: Vec<FileTexts { path, before,
after }>` (skipped when empty). The daemon snapshots the object's text files
before a write and after it, keeps changed files, and leaves them out for
non-diffable types and over 256 KiB in total. The old `before`/`after` fields
are still read and become one `page.md` file. The feed keeps, per file, the
first `before` and the last `after` of the turn.

### D6. One diff view for several files

`ObjectDiff` takes `files`; with one file it looks as today, with several it
shows a heading per file (a table's name for `tables/<name>.csv`, else the file
name). `app.diff` becomes `{ uuid, title, files }`.

### D7. Naming

The Page kind's label becomes Note: New menu, palette ("New note"), row menus
("Rename note", "Move note", "Delete note"), tree filter already says Notes.
Ids (`page.new`, `page` kind id, test ids) stay, so hotkeys and tests keep
their handles.

## Risks

- A large CSV diff is slow to render: the 256 KiB cap applies per file.
- Restoring raw files bypasses database validation: the files were valid
  when committed, and the database reader reports a broken table as before.
