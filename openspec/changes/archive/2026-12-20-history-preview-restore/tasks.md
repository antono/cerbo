## 1. Core and daemon

- [x] 1.1 `core::git`: versions of `vault/<uuid>/page.md` at a commit and its parent; `meta.ttl` at a commit; tests
- [x] 1.2 `commit_objects` takes an optional body
- [x] 1.3 `Call::GitPageVersions`, `Call::GitRestore`, protocol 19
- [x] 1.4 Daemon handlers; restore through rename / move / edit, then commit only the object; tests

## 2. Desktop

- [x] 2.1 Tauri commands `git_page_versions`, `git_restore`
- [x] 2.2 `app.diff.title`; `openDiff` takes a title
- [x] 2.3 History entry: description, Preview, Restore; no diff; confirmation on uncommitted changes

## 3. e2e and checks

- [x] 3.1 e2e on desktop and phone: Preview shows del/ins; Restore makes a new commit; the confirmation
- [x] 3.2 Builds, unit tests, svelte-check
