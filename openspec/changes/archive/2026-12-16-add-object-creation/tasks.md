# Tasks

## 1. Core: listing and moving objects

- [x] 1.1 Add `object::object_list` (D1) and rebuild `page::page_list` on it; verify unit tests: every type listed, temp dirs and two-class objects skipped, `page_list` unchanged
- [x] 1.2 Switch `folder_rename` and the layout pruning in `tree.rs` to every non-view object; verify a test that renaming `img` moves a page and an attachment, and that a pinned folder holding only an ontology is kept
- [x] 1.3 Default view: `all_pages = true` covers every non-view object (D2); verify a test that the default view lists an ontology and no view
- [x] 1.4 `object_move` and `object_rename` for any type (D5); verify tests that moving an ontology changes only `virtualPath` and renaming an attachment keeps its file name
- [x] 1.5 `object_create_typed` for `Product` and `View` (D4), error for other types; verify unit tests
- [x] 1.6 Attachment takes its page's virtual path (D7); verify a test for a page in `trips/berlin` and at the root
- [x] 1.7 Tree type filter in `ui_settings`, default hides `Attachment` (D6); verify load/save tests

## 2. Desktop commands

- [x] 2.1 Tauri commands `object_list`, `object_create`, `object_move`, `object_rename`, `ui_tree_filter_get/set`; `attachment_upload` and `attachment_fetch` take the page's uuid and call `attachment_add_bytes_to_page`; verify they are registered and `nix build .#cerbo-desktop` succeeds

## 3. UI: object kinds and the New menu

- [x] 3.1 Registry `src/lib/object-kinds/` with page, view and folder kinds (D3); verify a vitest for order and `kindsInTree`
- [x] 3.2 Toolbar New menu, empty-sidebar Add menu and folder row New submenu from the registry; palette `object.new.<id>`, `Ctrl+N` unchanged; verify vitest for generated actions
- [x] 3.3 New view: "Untitled view", empty, made active, title editable; Rename view and Delete view in the view switcher (not for "All notes"); verify vitest for the store functions
- [x] 3.4 e2e `object-creation` on desktop and phone (`asPhone`, `expectOnScreen` for the menu and every kind, `enlarge` + `expectReachable` for the folder dialog); verify it passes

## 4. UI: objects in the tree

- [x] 4.1 Load `object_list` into the store; `TreeRow` kind `object` (done as page rows carrying `objectType` / `noPage`, so drag, keys and order work unchanged) with type icon and accessible type name (D8); rows open through `openCerboObject`; verify vitest for the tree builder with mixed types and no views
- [x] 4.2 Row menu Open / Move to… / Rename / Delete for object rows; drag and keyboard move; verify vitest for menu items
- [x] 4.3 Type filter control; folders shown only when pinned or holding a shown row; Delete folder only for folders with no object at all; verify vitest for the folder rules
- [x] 4.4 e2e `object-tree` on desktop and phone: a vault with an ontology, an image attachment in a folder and a view; check rows, opening the image, the filter (attachments off, then on after reopening), move and rename; `expectScrollsToEnd` for the tree; verify it passes

## 5. Integration

- [x] 5.1 Run `nix build .#cerbo .#cerbo-desktop`, `cargo test`, `bun run test` (vitest; there is no `test` script) and the full e2e suite; verify all pass

## Workflow follow-up

- Start `add-database-crud`, which adds the database kind to this registry.
- Archive the change after review; update `vault-tree-view` "Default view shows every page" to point to `object-tree` when `tree-layout-as-view` is archived.
