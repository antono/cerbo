# Tasks

## 1. Core: type, storage, canonical form

- [x] 1.1 Add `ObjectType::Canvas` (label "Canvas", plural "Canvases", class `cerbo:Canvas`, text file `canvas.json`, diffable) to the type table in `core/src/object.rs` and `ObjectKind::Canvas` in `core/src/git/status.rs` and `git/message.rs`; verify with the type-table unit tests (seven types, `text_files` → `["canvas.json"]`)
- [x] 1.2 `core/src/canvas.rs`: `Canvas`, `Node`, `Edge` with known fields and flattened `extra`; `canvas_read`, `canvas_write` (validation: unique ids, edges to existing nodes, required fields per type), canonical serializer (D2); verify with unit tests: round trip keeps unknown fields and order, same canvas from two key orders gives the same bytes, each invalid case refused
- [x] 1.3 Object creation: `object_create` of a Canvas writes an empty `canvas.json`; `canvas_create(ctx, title, virtual_path)`; verify with a unit test
- [x] 1.4 `core/src/canvas_edit.rs`: `CanvasOp` and `canvas_edit(ctx, uuid, ops, base_version)` applying all or none, generated ids, `RemoveNode` drops edges, `null` removes optional fields, stale `base_version` refused; verify with unit tests per op and for the all-or-none failure naming the op index

## 2. Core: graph, git, merge

- [x] 2.1 Canvas branch in `semantic::graph::ObjectTriples::read_with`: citations for file cards and `cerbo:` links in text cards, typed triples for CURIE/IRI-labelled edges between file cards (D3); verify with index tests: backlinks list the canvas, SPARQL finds `?b schema:author ?a`, a plain label adds nothing, removing the edge removes the triple
- [x] 2.2 `canvas.json` as text: `.gitattributes` rule in `git::init::attribute_rules`, `OBJECT_TEXT_FILES`/`is_lfs_path` in `layout.rs`; verify with the existing gitattributes and LFS path tests extended for `canvas.json`
- [x] 2.3 `canvas::merge_canvas(base, ours, theirs)` (D4) and its hook in `git::sync` step 2; verify with unit tests for every scenario of "Canvases merge by card in sync" and a sync test where two devices move different cards without conflict

## 3. Daemon and MCP

- [x] 3.1 `Call::CanvasList`, `CanvasRead`, `CanvasCreate`, `CanvasEdit` in `core/src/rpc/mod.rs` with `vault()`, `is_write`, `action`; verify with an rpc unit test
- [x] 3.2 cerboid ops and dispatch; approval summary naming the canvas and counting added/changed/removed nodes and edges; verify with a cerboid unit test of the summary
- [x] 3.3 MCP tools `canvas_list`, `canvas_read` (with titles of file cards), `canvas_create`, `canvas_edit` in `cerboid/src/mcp/mod.rs`, writes in the write list; verify with MCP end-to-end tests: tool lists at `read` and `auto`, create, edit with three ops, one bad op leaves the canvas unchanged, `canvas_read` of a note refused, `page_delete`/`page_restore` of a canvas
- [x] 3.4 Guides: `usage` and `management` guide text and skill files, vault `AGENTS.md`/`README.md` generated text if it lists types; regenerate skill files; verify the guide tests pass

## 4. Obsidian import

- [x] 4.1 Stop skipping `.canvas` in the Obsidian dialect; scan and plan a canvas source with its uuid; drop the `.canvas` clause from the "Skipped files" requirement of `openspec/changes/add-vault-import/specs/vault-import/spec.md`
- [x] 4.2 Writer: parse, rewrite `file` paths to `cerbo:///<uuid>` (keep `subpath`), rewrite wikilinks in text cards, unresolved paths into the report, invalid file → attachment with reason, canvas count in the report; verify with import tests for each scenario of `canvas-import`
- [x] 4.3 `cli/man/cerbo.md`: `import-vault` imports canvases; MCP tool list names the canvas tools; verify with `nix build .#cerbo`

## 5. Desktop app

- [x] 5.1 Add `@xyflow/svelte` with `bun add`, regenerate `nix/bun.nix`; verify `nix build .#cerbo-desktop` still builds
- [x] 5.2 `src-tauri/src/canvas.rs`: `canvas_read`, `canvas_create`, `canvas_edit` commands; store helpers (`newCanvas`) in `stores.svelte.ts`
- [x] 5.3 Object kind `src/lib/object-kinds/canvas/kind.ts` (after Database, right panels links/agent/history) and viewer plugin `src/lib/viewers/canvas/viewer.ts`; verify with the registry tests (kinds order Note, View, Database, Canvas, Folder)
- [x] 5.4 `src/lib/viewers/canvas/flow.ts`: JSON Canvas ↔ Svelte Flow mapping, geometric group parents, board diff → `CanvasOp[]`; verify with unit tests: no-edit round trip yields no ops, move → one `UpdateNode`, deleted card → `RemoveNode`, new edge sides
- [x] 5.5 `CanvasViewer.svelte` and card/edge components: render all card kinds and colours, open object from card, missing-object card, toolbar (add text/object/link, delete, zoom, fit), text editing, edge drawing and label editing, debounced save with `base_version`, reload on refusal and on outside change
- [x] 5.6 Phone layout: full-screen board, toolbar on screen, text and picker dialogs reachable

## 6. Tests and gates

- [x] 6.1 Desktop e2e (`e2e/specs/`): open a canvas, add text and object cards, connect them, reload and see them; open object from card; New ▸ Canvas
- [x] 6.2 Phone e2e with `asPhone()`: toolbar `expectOnScreen()`, add a text card, text dialog `enlarge()` + `expectReachable()`
- [x] 6.3 Run `cargo test` for `cerbo_core`, `cerboid`, `cerbo`, `cargo clippy`, `bun run check`, frontend unit tests, `nix build .#cerbo .#cerbo-desktop`, then e2e; verify all pass (2026-12-30: vitest, svelte-check, cargo test and nix build pass; e2e: the green E2E run of `fc03458`.)
