# Tasks

## 1. Core: temporary store

- [x] 1.1 The store in `core/src/temporary.rs`: its root and context per vault, `holds(uuid)`; unit tests: held, not held, not a UUID
- [x] 1.2 Create an object into the temporary store for Note, Database and Canvas with the ordinary object functions; test per type that create + read + change works and `vault/` gains no file
- [x] 1.3 List, save (rename, with copy-to-`.saving` fallback), discard and clear in core; tests: save keeps UUID, title, virtual path and files; save across two temp dirs uses the fallback; clear removes every vault's folder
- [x] 1.4 Test that enumeration skips temporary objects: object list, metadata index build, search and git status stay unchanged with a temporary object present

## 2. Protocol and daemon

- [x] 2.1 Protocol 23: `temporary` (default false) on `Call::PageCreate`, `DatabaseCreate`, `CanvasCreate`; `Event::TemporaryChanged`; `Call::TemporaryList`, `TemporarySave`, `TemporaryDiscard`, `TemporaryClear`; parse tests, including a request without the new field
- [x] 2.2 `VaultHandle::temporary()` and `begin_temporary`: the four calls, and reads and writes of a temporary object, with no approval, change log or journal; `TemporarySave` indexes the object and emits `saved`; `cerboid/tests/temporary.rs`
- [x] 2.3 Refuse a temporary create when no app connection is subscribed; test with none, with a CLI subscriber, with a window, and after the window left
- [x] 2.4 MCP: `temporary` on `page_create`, `database_create`, `canvas_create`; `memory_create`, `view_create` and `ontology_create` refuse it; read / update / edit results carry `temporary: true`; MCP tests for each scenario of "Creating a temporary object" and "Tools work on a temporary object by UUID"
- [x] 2.5 Test that a session in approve mode creates and changes a temporary object with no approval request

## 3. Agent instructions

- [x] 3.1 Add the rule to `INSTRUCTIONS`, `guide/usage.md` and `guide/management.md`; regenerate `.agents/skills/cerbo-mcp-*`; test that the server instructions name temporary objects
- [x] 3.2 The open-object note says "temporary" for a temporary object (`cerboid/src/sessions`); unit test
- [x] 3.3 Check `tutorial.cerbo/AGENTS.md` and `cli/man/cerbo.md` for guide text that changed and update it; verify with a grep for the old text

## 4. Tauri

- [x] 4.1 Commands `temporary_list`, `temporary_save`, `temporary_discard`, `temporary_clear`; pass `temporary` of daemon events to the webview
- [x] 4.2 Clear at start before the first list, and in the exit path after the exit commit; verify by starting the built app with a leftover folder in the cache and finding it gone

## 5. Window: main area and sidebar

- [x] 5.1 Store: temporary list per vault, filled at start and on vault switch, updated by events; open a temporary object on `created` + `temporary` for the open vault; store tests (opens, other vault only lists, save and discard update the list)
- [x] 5.2 `--temporary-bg` token for both themes in `src/app.css`; the bar component with "Save to Vault" and "Discard" on `.editor-wrap`; catalog entry, looked at in both themes in the catalog (`bun run catalog`)
- [x] 5.3 Save to Vault: flush pending edits, call save, refresh tree and git status, error message on failure; Discard: confirmation, then the object that was open before; vitest for both
- [x] 5.4 "Temporary" sidebar section above the tree with rows and the row menu (Open, Save to Vault, Discard); hidden when empty; catalog entry
- [x] 5.5 A `cerbo:` link to a temporary object that is gone shows the "temporary object is gone" message and keeps the open object; vitest
- [x] 5.6 e2e, desktop and phone (`e2e/specs/phone.ts`): the fake agent creates a temporary note and a temporary database; each opens with the bar; `expectOnScreen` for both buttons, `expectScrollsToEnd` for the note; the section lists them and the tree does not; save moves one to the tree; discard removes the other; sync commits nothing while a temporary object exists

## 6. Quit dialog

- [x] 6.1 `ExitConfirmation.svelte`: list unsaved temporary objects of every vault (title, type, vault name when not the open one) with a "Save to Vault" button each; saved rows marked; unchanged with none; catalog entry in both themes
- [x] 6.2 Keyboard: `Tab` reaches every button, `Esc` dismisses; vitest or e2e
- [x] 6.3 e2e, desktop and phone: quit with two temporary objects, save one, quit, start again: the saved one is in the tree and the other is gone; a run with `enlarge()` where `expectReachable()` still reaches "Cancel" and "Quit"

## 7. Integration checks

- [x] 7.1 `nix build .#cerbo .#cerbo-desktop`, cargo tests, vitest and svelte-check pass
- [x] 7.2 Full e2e suite passes (the green E2E run of `fc03458` on GitHub, on its release build)
- [ ] 7.3 By hand with a real agent: ask for a detailed report and see a temporary object open with a summary and a link in the chat

## Workflow follow-up

- Archive the change after review.
