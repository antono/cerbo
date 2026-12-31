# Tasks

Ids such as `tree-15` are entries of `parity/*.md`. "Verify: <ids>" means that a test of the package names those ids with `covers!` and passes under `cargo nextest run -p cerbruno-<package> --locked`, in the dev shell inside `cerbruno/`. Section numbers are those of `design.md`.

Only one person builds, one build at a time (section 2, "One build at a time").

A task of sections 2 to 9 is ticked when every id it names passed in the last full run of 2026-12-31: 1282 of 1282 tests, 447 of 459 ids. A tick says that the tests pass, not that a review or a person using the app found nothing: see 10.9 and 10.11. Which test proves which scenario of the spec is in `coverage.md`.

## 1. Foundation

- [x] 1.1 Split `cerbruno/` into the binary and eleven crates, move today's code into them, and add all dependencies and `Cargo.lock` (2, 7.1); verify that `cargo check --workspace --locked` passes and the old tests still pass
- [x] 1.2 Add `cargo-nextest` and a software Vulkan driver to `devenv.nix`; verify that nextest runs with the `run.sh` runner and that a smoke test draws under Xvfb
- [x] 1.3 `backend`: lanes, start and quit steps, vault session with its gate, watcher (4.1-4.4); verify with tests for the order of file jobs, each gate answer, and an outside change that arrives as an event
- [x] 1.4 `backend`: index and daemon link (4.5, 4.6); verify with a real `cerboid`: start it, lose it, reconnect, leave it running (agent-02, 05-07, vault-18, 19), and with an index that another process holds
- [x] 1.5 `shell`: plugins, actions, keys, events, services, `after_flush` and `Doc` (3); verify with tests for autosave, a refused overwrite, undo per page, a failed flush, and two actions that share a chord
- [x] 1.6 `shell`: toolbar, panels, tab strip, navigation, toasts and the confirmation dialog; verify: shell-02 to 06, 14, 15, 17, 32, 33, 35, 36, 43, 56, 73-76, 88, 90, 92, 93, 110-113, 121, viewers-01, 03, vault-103
- [x] 1.7 `shell`: theme, icons, control sizes and shared widgets; verify: tree-06, 07, shell-133 to 136, 139-147, and by looking at `--snap` images in light and dark
- [x] 1.8 `testkit`: test homes, fixtures, daemon, remotes, scripted agent, UI driver, `covers!`, `parity.toml` and the `parity` program (6); verify that the program lists every id (429, and 459 since 2026-12-31), and that an unknown id and a missing `cerboid` fail with a clear message
- [x] 1.9 Try the uncertain points of 7.7; verify that each has a small test that stays, and that `design.md` says what was found
- [x] 1.10 Freeze: port the prototype's tree and editor onto the contract as the first two plugins; verify that all crates build and the 51 foundation ids pass

## 2. Tree (P1)

- [x] 2.1 Rows, folders, type filter, refresh and keyboard; verify: tree-01 to 05, 08-12, 25, 39, 40, shell-24, 25, 28, editor-46, 60, 83, agent-90
- [x] 2.2 Moving rows by drag, keyboard and dialog, also inside views; verify, reading the stored layout: tree-13 to 16, 18, 21
- [x] 2.3 Creating, renaming and deleting, with truthful questions; verify: tree-17, 19, 20, 22-24, 26-31, 38, shell-09, 23, 114, viewers-05
- [x] 2.4 View switcher and query nodes; verify: tree-34 to 37
- [x] 2.5 Trash; verify: tree-41 to 44
- [x] 2.6 Temporary objects, cleared only when no other app runs; verify: tree-45 to 54

## 3. Write mode (P2)

- [x] 3.1 Speed first (5.2): profile, parse by block, reuse decorations; verify that random edits give the same result as a full parse, and record the medians of `examples/typing.rs` at 200 KB and on a page with 137 tables and pictures in `cerbruno/README.md`
- [x] 3.2 Syntax shown per element, task boxes, code colours, links, pictures and tables; verify: editor-01 to 10, 75
- [x] 3.3 Caret and scroll position, title, mode switch, save state and format toolbar; verify: editor-11 to 13, tree-32, 55, shell-16, 41, 46
- [x] 3.4 Pickers for links, mentions and emoji; verify: editor-14 to 24
- [x] 3.5 Dropped and pasted files; verify: editor-47 to 51
- [x] 3.6 Budgets for typing, opening and leaving a page; verify: editor-68 to 74

## 4. Reading, links and changes (P3)

- [x] 4.1 Provide `Services::markdown` first, with Cerbo's links, mentions, pictures and diagrams, and raw HTML as text; verify: editor-36, 37, 40-43, 52, 81
- [x] 4.2 Reading mode with task boxes, scrolling and outline; verify: editor-38, 39, 44, 45, tree-56, shell-26, 27, 106-109
- [x] 4.3 Following links, by uuid only (`[[Title]]` is plain text); verify: editor-25 to 31, 35, tree-57, 58
- [x] 4.4 Picture viewer, fullscreen zoom, choice of a viewer, attachments; verify, with a PDF that opens outside: editor-53, 54, 65-67, viewers-02, 74-76, git-33
- [x] 4.5 `Services::diff` and the question about outside changes, where Escape changes nothing; verify: editor-57 to 59, 61-64, git-11

## 5. Search, commands and layout (P4)

- [x] 5.1 Search window, text mode, command mode and history; verify: shell-07, 08, 42, 57-70
- [x] 5.2 Links tab with similar notes; verify: shell-89, 91, 94-97, 102-105
- [x] 5.3 SPARQL console; verify: shell-19, 122-125
- [x] 5.4 Toolbar menus, theme button, help, About and going back and forward; verify: shell-01, 18, 20-22, 29, 31, 39, 40, 47, 115-119, 137, 138
- [x] 5.5 Wide, medium and narrow layouts; verify: shell-48 to 55
- [x] 5.6 Quit dialog and a link given at start; verify: shell-81, 120

## 6. Vaults and agent settings (P5)

- [x] 6.1 Selector, new vault, adding a folder that is checked first; verify: vault-01 to 11, editor-79, shell-10 to 13, 44, 45
- [x] 6.2 Vault info, rename, move and remove; verify: vault-12 to 17
- [x] 6.3 Required rename and migration; verify on copies of old vaults: vault-21 to 25, viewers-65
- [x] 6.4 Import; verify: vault-94 to 97
- [x] 6.5 Clone and git set-up, with a stub for sign-in; verify against a local remote: git-20 to 28, vault-98 to 102
- [x] 6.6 Agent permissions, host paths, MCP switches and Agilo; verify: agent-41, 64-67, 77, 80-86

## 7. Databases and canvases (P6)

- [x] 7.1 Grid with cell editors, rows and tables; verify, reading the files: viewers-06 to 09, 11-15, 18, 19
- [x] 7.2 Column dialog with types, units and meaning; verify: viewers-10, 16, 17, 20, 21
- [x] 7.3 Canvas with cards, edges, groups and zoom; verify, reading the file: viewers-36 to 45, tree-59, 60

## 8. Agent (P7)

- [x] 8.1 Feed as pure code, from session events to rows; verify with unit tests ported from `feed.ts`
- [x] 8.2 Tab, composer, sessions and connection states; verify with the scripted agent: agent-01, 03, 04, 08-13, 23, 28-31
- [x] 8.3 Attachments, context and comments; verify: agent-14, 15, 18-22, viewers-77, 78
- [x] 8.4 Feed, tool groups and approvals; verify: agent-24 to 26, 35-40, editor-80
- [x] 8.5 Model choice, context use and Agilo; verify: agent-54 to 59, 61-63, 87

## 9. Git and ontologies (P8)

- [x] 9.1 Provide `Services::sign_in` first: passwords, key passphrases, host keys; verify against local HTTP and SSH remotes: git-29 to 32
- [x] 9.2 Indicator, commit and sync, notices and conflicts; verify: git-01 to 09
- [x] 9.3 History of an object and of the vault, restore and discard; verify: git-10, 12-18
- [x] 9.4 Commit on exit; verify: git-19
- [x] 9.5 Ontology viewer with tree, search and card; verify: viewers-57 to 61

## 10. Integration

- [x] 10.1 Build the app with all eight plugins; verify that `cargo nextest run --workspace --locked` passes
- [x] 10.2 Add whole-app tests: a comment that reaches the agent, a sync during an edit, quitting with everything unsaved, editing with no daemon; verify that they pass
- [x] 10.3 Add the seven smoke tests of 6.4; verify that they pass under Xvfb
- [x] 10.4 Run the `parity` program (447 of 459); verify that at least 414 of 459 ids are covered, and that every id without a test is in section 9 with its reason
- [x] 10.5 Check the entries marked ≈ in 8.3 by hand against `parity/`; verify that every difference is fixed or is a requirement of `native-desktop-ui`
- [ ] 10.6 Move, resize and maximize the window by hand on Wayland and X11 (shell-34, 37, 38); verify against "Window border" in the spec and record the result in `cerbruno/README.md`
- [x] 10.7 Update `cerbruno/README.md`: how to run and test, measurements, what is left out; verify that its commands run as written
- [x] 10.8 Verify that `core/`, `cerboid/`, `cli/`, `src-tauri/`, `src/`, `e2e/` and the main `Cargo.lock` are unchanged
- [x] 10.9 Fix the findings of the review of 2026-12-31, first the losses of data: view changes that wait on the index when the app quits, a temporary object saved while one types or quits, refused database edits that leave no trace, a table that changes under an edited cell, and writes during a git operation (3.6); verify with a test for each that fails without the fix (checked for these five by removing each fix)
- [x] 10.10 Release run of `examples/typing.rs` (5.2 ms at 200 KB) and of `tests/speed.rs` with `CERBRUNO_BUDGETS=1` (all pass), and new measurements of start, memory and size (done); verify the goals of 5.2 and write the numbers into `cerbruno/README.md`
- [ ] 10.11 Fix the 24 problems found by using the built app on 2026-12-31, first the loss of data: the question about an outside change took the keyboard from somebody who was typing. The decisions are in 3.10 of the design; verify with a test for each fix, and use the app once more. Fixed, and used once more on 2026-12-31 under Wayland and X11 (start, typing, tables, search, the console, both themes). Open: go through the 24 and name the test of each
- [x] 10.12 Give every scenario of the spec that `coverage.md` lists without a test one, or a reason why it is checked by hand; verify that the list there is empty but for those reasons

- [x] 10.13 Open the same vault in the built `cerbo-desktop` and `cerbruno` at once ("Both apps on one vault" of the base spec); verify that both show its objects and that neither replaces the daemon of the other, and record the result in `coverage.md`
- [x] 10.14 Close the gaps found by the comparison with the old app: "Copy code" with the language on code blocks of the agent, "Opening vault…" while another vault is read, errors for wrong arguments, and tests for restoring a database and an attachment, "Commit and migrate" on no branch, an attachment that comes with a later sync, a database change of the agent as a diff, and the 30 ids added on 2026-12-31. Verify that all of these tests pass in a full run

## Workflow follow-up

- Archive the active changes that hold specs named by `native-desktop-ui` first (`replace-carta-editor`, `improve-editor-experience`, `unify-window-toolbar`, `page-search-text-mode-and-history`, `temporary-objects`, `add-canvas-object`, `fix-canvas-pinch-zoom`, `view-objects-drag-links`, `add-vault-import-ui`, `add-cerboid-daemon`).
- Then archive this change, after the person agrees.
