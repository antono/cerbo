# Tasks

## 1. Core: views reference any object

- [x] 1.1 Replace `ViewNode::Page` with `Object` (serde `object`, alias `page`), validate any live object and resolve pages/objects/missing in `core/src/view.rs`; verify with unit tests for canvas/attachment and deleted object plus legacy `page` parsing
- [x] 1.2 Update core callers, CLI/MCP descriptions and man page text for object nodes; verify `cargo test -p cerbo-core` and affected tests pass
- [x] 1.3 Update `src/lib/view-tree.ts` and its tests for `object` stored nodes, arbitrary drop helpers (before/after/inside/root, folder cycle/no-op) and `appendPage`/`hasRootPage` naming; verify vitest passes

## 2. Sidebar views: drag and context menus

- [x] 2.1 Enable drag-and-drop in custom views in `PageList.svelte` using the new helpers and save via the store; verify unit tests plus manual/e2e drag ordering of folders and objects
- [x] 2.2 Offer full object actions (including Copy link and Add to view for every object, and object actions in view rows) in `tree-menu.ts`/`PageList.svelte`; verify updated `object-tree.test.ts` passes
- [x] 2.3 Update `docs/desktop.md`, `docs/cli.md` if needed, and `cli/man/cerbo.md` for view objects and drag behavior; verify docs match UI/CLI

## 3. External links and hover popover

- [x] 3.1 Centralize external schemes including `tg` in `link-guard.ts`, use it in preview and agent markdown/DOMPurify, update `navigation.rs` and `capabilities/default.json`; verify JS and Rust tests cover `tg://`
- [x] 3.2 Implement `link-preview.ts`, install it in `+layout.svelte`, style in `app.css`; verify jsdom tests for hover/focus/hide behavior
- [x] 3.3 Update `docs/desktop.md` and guide/man references for link hover and `tg:`; verify documentation mentions the behavior

## 4. Object view modes and canvas zoom

- [x] 4.1 Make the canvas viewer mode-aware in `CanvasEditor.svelte` (view mode read-only, edit mode controls/interactions, floating/Ctrl+E toggle available for editable viewers) and fix the zoom in/out buttons using live viewport helpers; verify canvas unit/e2e coverage and `bun run check`
- [x] 4.2 Update `docs/desktop.md` and relevant canvas notes for view mode by default and the edit toggle

## 5. Verification

- [x] 5.1 Run `cargo test` (core, cerboid, cli, src-tauri) and `bun run check` / vitest; fix any failures
- [x] 5.2 Update the canvas e2e spec for view mode by default and the zoom buttons; verify it with `bun run build` and targeted checks
- [x] 5.3 Run the desktop and phone e2e suite and `nix build` for the changed packages before merging (2026-12-30: vitest, svelte-check, cargo test and nix build pass; e2e: the green E2E run of `fc03458`.)

## Workflow follow-up

- Propose archiving this change once the user agrees.
