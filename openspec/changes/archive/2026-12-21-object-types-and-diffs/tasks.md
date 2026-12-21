## 1. Core: the object type table

- [x] 1.1 `ObjectType`: remove `Source`, its read-only checks, `object_import` and the CLI `import` command (man page, test); rename `Product` to `Note` (JSON too; `"Product"` and `"Source"` still read as `Note`); read `schema:WebPage` as `Note`; fix its uses (symlink, git status, tests)
- [x] 1.2 `ObjectType::all()`, `label()`, `text_files(dir)`, `diffable()`; serializable `ObjectTypeInfo { type, label, diffable }`
- [x] 1.3 Unit tests: the table, database file order, legacy WebPage reads as Note

## 2. Core: versions per file

- [x] 2.1 `GitRepo::object_versions(commit, uuid)` → `ObjectVersions { diffable, files: [FileVersions { path, before, after, too_large }] }` (replaces `page_versions`)
- [x] 2.2 `object_at` returns every file of the object folder in the commit (path → bytes)
- [x] 2.3 Tests: note edit, database table edit, attachment not diffable

## 3. Daemon

- [x] 3.1 RPC: `Call::GitObjectVersions` replaces `GitPageVersions`; protocol 20
- [x] 3.2 `git_restore` writes all files (title/folder via rename/move, `page.md` via page write, rest raw, removes extra files), syncs the index, commits
- [x] 3.3 Agent feed: `FileTexts` list on `PageChanged` (`files`), old `before`/`after` still read; snapshot text files for diffable types, 256 KiB cap
- [x] 3.4 Tests: restore a database (table removed, schema back), restore an attachment, feed carries a database table change

## 4. Desktop app

- [x] 4.1 Tauri commands `object_types`, `git_object_versions` (drop `git_page_versions`)
- [x] 4.2 Store loads the type table once; `isDiffable(type)`
- [x] 4.3 `app.diff = { uuid, title, files }`; `openDiff` takes files; `ObjectDiff` shows a section per file (table name for `tables/*.csv`), too-large note
- [x] 4.4 History: Preview only for diffable types; Restore for all; works for database, ontology and attachment views
- [x] 4.5 Agent feed keeps first `before` / last `after` per file; legacy before/after → `page.md`; the row opens the diff for any object with files
- [x] 4.6 Page kind label → Note: New menu, palette, row menus ("Rename note", "Move note", "Delete note", "New note here")
- [x] 4.7 vitest: feed per-file merge, kind labels

## 5. e2e (desktop and phone)

- [x] 5.1 History of a database: Preview shows the table section; Restore brings rows back
- [x] 5.2 History of an attachment: Restore only
- [x] 5.3 Agent "Changed" row of a database opens its diff
- [x] 5.4 Update e2e that look for "Page" labels

## 6. Ship

- [x] 6.1 Rust tests, vitest, svelte-check, builds
- [x] 6.2 Sync specs and archive the change
