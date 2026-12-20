## 1. Protocol and daemon

- [x] 1.1 `OpenState`/`OpenRef` in `core/src/rpc/mod.rs`; `SessionSend.open` optional, with a parse test
- [x] 1.2 cerboid: last told state per live session; `build_prompt` adds the note when it changed; unit tests (first, same, changed, none)
- [x] 1.3 Tauri `session_send` passes `open`

## 2. Window

- [x] 2.1 `openNow()` from the open object (page or viewer) and the active view (default "All notes" included)
- [x] 2.2 The store sends it when a message goes, queued ones too; store tests

## 3. Checks

- [x] 3.1 e2e (desktop and phone): the fake agent gets the note on the first message and after opening another page, not when nothing changed; the feed does not show it
- [x] 3.2 vitest, svelte-check, cargo tests
