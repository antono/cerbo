# Parity: sidebar and objects (area `tree`)

What cerbruno must do to match the Tauri desktop app for the page tree, row
menus, drag and drop, folders, the type filter, views, object creation, the
trash view and temporary objects.

Sources: the main specs desktop-page-tree, desktop-tree-editing,
desktop-view-switcher, sidebar-navigation, object-tree, object-creation,
object-types, object-trash, trash-view, vault-tree-layout, vault-tree-view,
vault-views, page-virtual-path, page-crud and icon-system, and the deltas of the
active changes `temporary-objects` (temporary-objects, application-lifecycle)
and `view-objects-drag-links` (desktop-view-switcher, external-links,
object-tree, object-view-modes, vault-views). Where a delta modifies a main
requirement there is one entry and it follows the delta.

- **UI**: cerbruno must implement it. **SHARED**: core or cerboid already does
  it; cerbruno must call it and not break it. **OUT**: with the reason.
- All facts were read from the code. No build or test was run for this file.
- Line numbers are those of this branch at the time of writing.
- Shared behaviour is described once in section 0; entries point to it.
- e2e files are in `e2e/specs/vault/` unless a folder is given.

## 0. Reference tables (used by the entries)

### 0.1 What cerbruno has today

- `cerbruno/src/vault.rs` calls `cerbo_core::tree::folder_tree`
  (`core/src/tree.rs:356`) once at start; `worker.rs` knows only read, save and
  overwrite. No reload, watcher, daemon connection, menu, dialog, toolbar
  button, filter, view, trash, create, rename, move or delete.
- The tree opens rows on click and has a type badge. Folder ids are `path/`,
  object ids are the uuid. That is not enough for views, where one object may
  stand in several rows: a row needs its own key plus an object uuid.
- `TreeNode::Page` does not carry the object type, and `folder_tree` has no type
  filter and no count of hidden objects. Build the rows in cerbruno from
  `object::tree_objects` (`core/src/object.rs:879`) plus `tree::tree_layout`
  (`core/src/tree.rs:156`), as the old app does, or extend `folder_tree`.
- The Rune kit's `TreeModel` has expand state, a cursor, `reveal`, `on_menu`,
  inline edit and optional multi-select. Its default keys differ from 0.3
  (typing a name jumps to it; no j/k/h/l, no wrap, no Alt+arrows), and no drag
  was found in its tree module. The kit's `sortable` module has tree roles and
  "drop onto a row"; whether it gives the zones of 0.4 has to be tried.

### 0.2 Rows

Order inside the sidebar: view switcher, Temporary section, tree. The tree has
the accessible label "Page tree".

- Row: chevron (folders only), 14 px icon, label. Left padding: folder
  `0.5 + depth * 0.875` rem, object `0.75 + depth * 0.875` rem.
- Folder: icon Folder / FolderOpen, muted label of weight 500, tooltip is the
  full path. A query folder of a view has the Search icon.
- Object: icon by type (0.7). The row of the open object has the accent
  background. Types other than Note add ", <Type>" for screen readers only.
- Hover buttons, only in "All notes": folder "New note here", "Rename folder";
  object "Move to…", "Rename", "Delete".
- Click on a folder toggles it; click on an object opens it; click on a missing
  object does nothing. No rows: "No pages yet."
- When the open object changes, its ancestors expand and its row scrolls into
  view by the smallest move. Collapsing a folder does not scroll.

### 0.3 Keys, with focus in the tree and no input focused

| Key | Action |
|---|---|
| `j`, `ArrowDown`, `Tab` | next visible row, wraps to the first |
| `k`, `ArrowUp`, `Shift+Tab` | previous visible row, wraps to the last |
| `h`, `ArrowLeft` | collapse an expanded folder, else go to the parent row |
| `l`, `ArrowRight` | expand a collapsed folder, else go to its first child |
| `Enter` | toggle a folder, open an object |
| `Space` | toggle a folder, nothing on an object |
| `r` | rename the object, or Rename folder; not in a view |
| `m` | Move dialog for an object, Rename folder on a folder; not in a view |
| `Delete`, `Backspace` | delete an object after asking; nothing on a folder; in a view removes the row at once |
| `Alt+ArrowUp`, `Alt+k` | swap with the previous sibling, focus stays on the row |
| `Alt+ArrowDown`, `Alt+j` | swap with the next sibling, focus stays on the row |

With focus in the sidebar but on no row, `r`, `m` and `Delete` act on the open
page. A key the tree handles never reaches the preview. Source: `treeKeyAction`
in `src/lib/page-tree.ts:374`, handlers in `src/lib/PageList.svelte`.

### 0.4 Drag

- Left button; the drag starts after more than 4 px of travel, otherwise it is a
  click (`src/lib/tree-drag.ts:19,24`).
- Zones (`tree-drag.ts:32`): object row: top half before, bottom half after.
  Folder row: top quarter before, middle half inside as last child, bottom
  quarter after, or inside as first child when the folder is expanded and has
  children. Query rows of a view: only before and after (`view-tree.ts:197`).
- While dragging: dragged row at 50% opacity, a ghost label at the pointer
  (+12, +8 px), a grabbing cursor, a 2 px line in the primary colour at the
  row's indent, or the target folder highlighted with an outline. Below the
  rows a dashed zone says "Drop here to move to the root", in a view "Drop here
  to move to the end".
- No indicator and no effect: a folder over itself or its subtree, and a drop
  that would change nothing.
- `Escape` or the window losing focus cancels. The click that ends a drag does
  not open anything.
- The old app neither scrolls the list during a drag nor opens a collapsed
  folder under a resting pointer.

### 0.5 Menus

Object row (`src/lib/tree-menu.ts:33`), in order: Open; Add to chat context;
Move to…; Rename; Copy link; Move up; Move down; Remove from view (in a view,
danger); one "Add to view: <title>" per other view of the person's own; Delete
(danger). Move up and Move down are disabled at the ends. A missing object has
only Move up, Move down, Remove from view.

Folder row in "All notes": New note here; New database here; New canvas here;
New folder here; Rename folder; Move up; Move down; Delete folder (danger, only
when no object of any type, shown or hidden, is under it). Folder and query rows
of a view: Move up, Move down, Remove from view. Rows a query found have no
order entries and no Remove from view.

Empty sidebar space, only in "All notes": New note (hint `Ctrl+N`), New view,
New database, New canvas, New folder.

Clicks within 400 ms after a menu opened by right click are ignored.

### 0.6 Dialogs

`Enter` confirms, `Escape` and a click on the backdrop close. The footer shows
the hints "↵ to …" and "esc to close". A backend error stays in the dialog.

| Dialog | Content |
|---|---|
| Move Page | "Page: <title>", "Now in: <path or (root)>", field "Move to (empty = root)" prefilled and selected, button Move / Moving…. An unchanged path only closes it. |
| Rename Folder | "Folder: <path>", field "New name" with the parent prefix shown and the last segment prefilled and selected, hint "Every page under <path> moves to <target>.", error "name must not be empty", button Rename / Renaming…. A name with a slash is allowed. |
| New Folder | field "Folder path", prefilled `<folder>/` with the caret at the end, hint "The folder stays in the sidebar while empty, until you delete it.", button Create / Creating…, error "folder already exists: <path>" |
| Rename Page | "Current Title:", field "New Title", placeholder "Enter new title...", no button; `Enter` renames and the page opens |
| Rename <Type> | for views and objects without a page: field Name, error "name must not be empty", button Rename |
| Delete | "Delete note?", `This will permanently delete "<title>" and all its assets.`, Cancel / Delete / Deleting… (see 11.1: the text is wrong) |
| Delete view | "Delete view?", `"<title>" goes to the trash. Its pages stay in the vault.` |

Confirmation dialogs start with Cancel selected; arrows change the selection,
`Enter` activates it, `Escape` cancels, other keys are swallowed.

Path field (Move, New Folder): placeholder `notes/rust`. While typing it lists up
to 8 existing folders that start with the text (case ignored), without the exact
text. `ArrowDown` and `ArrowUp` cycle, `Tab` takes the highlighted or first one,
`Enter` takes a highlighted one, else submits; `Escape` closes the list first.
Rules, the same as `cerbo_core::vault::validate_virtual_path`: "NUL byte",
"leading or trailing slash", "empty segment (double slash)", "dot or dotdot
segment". A broken rule shows under the field and disables the button.
Source: `src/lib/virtual-path.ts`, `src/lib/VirtualPathInput.svelte`.

### 0.7 Icons and type names

Note FileText; Memory Brain; Database Database; Canvas Waypoints; Ontology
BookA; View ListTree; Attachment Paperclip, an image FileImage, a PDF FileText
(`src/lib/object-icons.ts:13`). An attachment is called Image, PDF or File
(`src/lib/object-label.ts`). Creation icons: note FilePlus, view ListTree,
canvas Waypoints, folder FolderPlus.

### 0.8 Settings on this device

`cerbo_core::ui_settings` (`core/src/ui_settings.rs`): `load:70`, `save:79`,
`merge:88`, `set_collapsed_folders:118`, `tree_hidden_types:130`,
`set_tree_hidden_types:141`, `set_active_view:150`. The last open page is
`vault::vault_update_last_page` (`core/src/vault.rs:422`). None of this goes into
the vault. Both apps share the file, so read and merge before writing.

## 1. The tree

### tree-01 desktop-page-tree: Sidebar renders pages as a tree
- scope: UI
- sees and does: rows as in 0.2. Each segment of `virtualPath` is a folder;
  pinned folders show even when empty, unpinned ones only while an object lives
  there. Listed children first, then folders before objects in name order. In a
  view, the nodes of the view in file order, whatever the pages' paths are.
- backend: `object::tree_objects` `core/src/object.rs:879`, `tree::tree_layout`
  `core/src/tree.rs:156`, `tree::build_tree:362`, `compare_names:416`. To port:
  `buildPageTree` `src/lib/page-tree.ts:195`, `flattenVisible:289`.
- tests: `page-tree` "shows a new page nested under its folder"; unit tests in
  `src/lib/page-tree.test.ts` (buildPageTree, flattenVisible).

### tree-02 object-tree: Tree lists every object but views
- scope: UI
- sees and does: notes, databases, canvases, ontologies, attachments and
  memories are rows at their virtual path, or at the root. No view is a row, the
  default view included.
- backend: `object::tree_objects` `core/src/object.rs:879`. `folder_tree` cannot
  be used as it is (0.1).
- tests: `object-tree` "shows the ontology at the root and hides attachments by
  default", "does not list views as rows".

### tree-03 object-tree: Object rows
- scope: UI
- sees and does: title, type icon and accessible type name (0.7). Activation
  opens the object as its `cerbo:` link does: a page in the editor, anything
  else in its viewer. Until a viewer is ported, say so in the main area.
- backend: `ObjectEntry` of `core/src/object.rs` has type, `has_page` and `file`.
  To port: `openTarget` in `src/lib/cerbo-open.ts`, `openCerboObject`
  `src/lib/stores.svelte.ts:1518`.
- tests: `object-tree` "names the type of an object row to assistive
  technology", "opens the image in its viewer from its row", "shows agent
  memories once turned on and opens one as a page".

### tree-04 desktop-page-tree: Folders expand and collapse
- scope: UI
- sees and does: click on the chevron or label toggles. New folders are
  expanded. The collapsed set is kept per vault over restarts, without paths
  that no longer exist, and follows a folder rename. Opening an object by any
  means expands its folders, marks its row and scrolls to it.
- backend: `ui_settings::set_collapsed_folders` `core/src/ui_settings.rs:118`.
  To port: `pruneCollapsed` `page-tree.ts:320`, `revealPath:326`,
  `carryCollapsed:337`.
- tests: `page-tree` "collapses and expands the folder from its row"; unit
  tests "folder helpers". No e2e covers the restart.

### tree-05 desktop-page-tree: Tree refreshes after every change
- scope: UI
- sees and does: after each create, rename, move, reorder, delete, restore or
  save, and after a change made outside, the tree is built again. The open
  object, focus and collapsed folders stay. If the open object was deleted, the
  first page of the list opens, or nothing if there is none.
- backend: lists as in tree-01. To port: the file watcher and the "did what the
  lists show change" worker, `src-tauri/src/index.rs:217-446` (200 ms wait), and
  `refreshAfterObjectChange` `stores.svelte.ts:1455`.
- tests: `outside-objects` "lists a page made outside the app, and a link to it
  resolves", "shows the new title after a rename outside the app", "drops a page
  removed outside the app, and links to it break", "does not reload the lists".

### tree-06 icon-system: Standardized Icon Components
- scope: UI
- sees and does: the same Lucide shapes as in 0.7, 14 px in the tree and 16 or
  18 px in buttons. The spec names Svelte packages; for cerbruno read it as "one
  Lucide vector set".
- backend: none. Rune's `icon()` element draws vector icons; the shapes have to
  be added to cerbruno.
- tests: `object-tree-memory-links` checks the memory icon; unit test
  `object-tree.test.ts` "draws each type with its own icon".

### tree-07 icon-system: Theme-Aware Icon Colors
- scope: UI
- sees and does: an icon has the colour of its text and follows light and dark.
- backend: none.
- tests: none of its own.

## 2. Keyboard in the sidebar

### tree-08 sidebar-navigation: Sidebar Arrow Navigation
- scope: UI
- sees and does: 0.3. Hidden rows are skipped, ends wrap, the preview does not
  scroll.
- backend: to port `treeKeyAction` `src/lib/page-tree.ts:374`.
- tests: `tree-editing` "moves focus with j and ArrowDown in preview mode"; unit
  test "steps over visible rows and wraps".

### tree-09 sidebar-navigation: Vim-style Sidebar Navigation
- scope: UI
- sees and does: `j`, `k`, `h`, `l` as in 0.3, not while an input has focus.
- backend: as tree-08. The type-to-jump of Rune's tree must be off.
- tests: `page-tree` "collapses with h and expands with l on the focused folder
  row"; unit tests "left collapses…", "right expands…".

### tree-10 sidebar-navigation: Folder rows respond to Enter, Space and arrows
- scope: UI
- sees and does: 0.3. A focused object opens on `Enter`.
- backend: as tree-08.
- tests: unit test "enter toggles a folder or opens a page; space only toggles".

### tree-11 sidebar-navigation: Move shortcut in the sidebar
- scope: UI
- sees and does: `m` on an object opens Move Page with its path; on a folder it
  opens Rename Folder. In an input it types an "m". In a view it does nothing.
- backend: tree-21, tree-22.
- tests: `page-tree` "moves the page to the root through the Move dialog and
  drops the folder" covers the dialog, not the key.

### tree-12 sidebar-navigation: Sidebar Tab Cycle
- scope: UI
- sees and does: `Tab` and `Shift+Tab` move over rows and stay in the tree.
- backend: as tree-08.
- tests: no e2e of its own.

### tree-13 desktop-tree-editing: Move a row with the keyboard
- scope: UI
- sees and does: `Alt` with the arrows or `j`/`k` swaps with a sibling and keeps
  focus; nothing at the ends. In a view it changes only that view.
- backend: `tree::folder_set_order` `core/src/tree.rs:494`, in a view
  `view::view_update` `core/src/view.rs:277`. To port: `moveBy`
  `page-tree.ts:484`, `moveAt` `view-tree.ts:168`.
- tests: `tree-editing` "moves the focused row up with Alt+ArrowUp and keeps
  focus on it"; unit test "moveBy swaps with a neighbour and stops at the ends".

### tree-14 desktop-view-switcher: Keyboard behaviour
- scope: UI
- sees and does: the same keys work in every view. `Shift+J` and `Shift+K` in the
  preview open the next and previous visible object of the active view that
  opens inside Cerbo, wrapping and skipping missing ones.
- backend: to port `steppableUuids` `page-tree.ts:409`, `openNextPage`
  `stores.svelte.ts:1595-1620`.
- tests: `page-navigation` "opens the next and previous page in sidebar order
  with Shift+J and Shift+K, wrapping around", "does not switch pages with Shift+J
  while typing in the editor". Not tested inside a view.

## 3. Drag and drop

### tree-15 desktop-tree-editing: Drag places a row before, after or inside
- scope: UI
- sees and does: 0.4. A drop first moves the object, if the folder changes, then
  stores the order of the target folder. Inside a folder expands it. Below the
  tree means last at the root.
- backend: `object::object_move` `core/src/object.rs:897` or `page::folder_rename`
  `core/src/page.rs:126`, then `tree::folder_set_order` `core/src/tree.rs:494`.
  To port: `placement` `page-tree.ts:454`, `dropPlacement` `tree-drag.ts:41`,
  `rootPlacement:57`, `placeRow` `stores.svelte.ts:1900`.
- tests: `tree-editing` "drags a page before another row", "drags a page into a
  folder, right after a row there", "drags a folder into another folder with its
  pages", "shows no drop indicator over a folder’s own subtree, and Escape
  cancels the drag"; `object-tree` "moves the ontology into a folder"; unit tests
  `tree-drag.test.ts`. No e2e drops below the tree.

### tree-16 desktop-view-switcher: Editing inside a view
- scope: UI (delta of `view-objects-drag-links`)
- sees and does: any stored row can be dragged before, after, into or out of a
  folder, or to the end, folders with their children. Only that view changes;
  paths and "All notes" do not. "Add to view: <title>" appends a reference at the
  root of the other view. "Remove from view" removes the row without asking.
- backend: `view::view_nodes` `core/src/view.rs:406`, `view_update:277`. To port:
  `dropViewNode` `view-tree.ts:239`, `dropViewNodeAtRoot:297`, `removeAt:154`,
  `appendObject:178`, `addableViews:29`; `stores.svelte.ts:1753-1786`.
- tests: unit tests `view-tree.test.ts` only. An e2e has to be written.

## 4. Row menus, folders, move, rename, delete

### tree-17 object-tree: Object row actions
- scope: UI (delta of `view-objects-drag-links`)
- sees and does: the object menu of 0.5. Rename of an object without a page
  changes only the title, so a file keeps its name. Delete asks first. Copy link
  puts `[<escaped title>](cerbo:///<uuid>)` on the clipboard; on failure "Copy
  link failed: …". Add to chat context puts a chip in the agent's input (agent
  area).
- backend: `object::object_move:897`, `object_rename:907`, `object_delete:612` in
  `core/src/object.rs`. To port: `src/lib/tree-menu.ts` (54 lines),
  `insertionFor` `src/lib/link-picker.ts:230`.
- tests: `object-tree` "moves the ontology into a folder", "renames the
  attachment and keeps its file"; unit tests "object row menu". No e2e for Copy
  link.

### tree-18 desktop-view-switcher: Object actions inside a view
- scope: UI (added by `view-objects-drag-links`)
- sees and does: the same menu in a view, plus Remove from view. A missing object
  offers only the order entries and Remove from view.
- backend: as tree-16 and tree-17.
- tests: unit tests only.

### tree-19 desktop-tree-editing: Row menu order and folder entries
- scope: UI
- sees and does: the folder menu of 0.5. The spec says "New page here"; the app
  says "New note here" and also offers a database and a canvas.
- backend: `tree::folder_set_order` `core/src/tree.rs:494`, `folder_delete:471`.
  `folder_tree` gives no count of hidden objects; count from `tree_objects`.
- tests: `tree-editing` "moves a row down from its menu", "offers Delete folder
  only for a folder without pages".

### tree-20 desktop-page-tree: Folder actions
- scope: UI
- sees and does: "Rename folder" and "New note here" as hover buttons and in the
  menu. The folder keeps its expanded state after the rename. Part of a failed
  rename is reported as "<n> pages could not be moved: <uuid>: <error>; …".
- backend: `page::folder_rename` `core/src/page.rs:126` (returns `changed` and
  `failed`). To port: `renameFolder` `stores.svelte.ts:1881`.
- tests: `page-tree` "renames a folder from its context menu"; `object-creation`
  "makes a page inside a folder from its row menu, and offers no view there".

### tree-21 desktop-page-tree: Move page dialog
- scope: UI
- sees and does: "Move Page" of 0.6 for any object, from the hover button, the
  menu, `m` and the command "Move note". A path of new folders makes them. The
  row then shows in its new place and stays the active one.
- backend: `object::object_move` `core/src/object.rs:897`;
  `vault::validate_virtual_path`. To port: `src/lib/virtual-path.ts`
  (suggestions and keys only).
- tests: `page-tree` "moves the page to the root through the Move dialog and
  drops the folder"; unit tests `virtual-path.test.ts`.

### tree-22 desktop-tree-editing: New folder dialog
- scope: UI
- sees and does: "New Folder" of 0.6. After it the folder is shown, expanded and
  scrolled to.
- backend: `tree::folder_create` `core/src/tree.rs:459`. To port: `revealFolder`
  `stores.svelte.ts:1849`.
- tests: `tree-editing` "refuses a folder that already exists in the New Folder
  dialog"; `command-palette` runs "New folder" with focus in the dialog.

### tree-23 page-crud: Rename page
- scope: UI
- sees and does: "Rename Page" of 0.6 from `r`, the menus and the command "Rename
  note". The first line of `page.md` changes with the title.
- backend: `object::object_rename` `core/src/object.rs:907`, which calls
  `page::page_update_title` `core/src/page.rs:58`. That function does not refresh
  the semantic index itself; the old app's watcher does it.
- tests: `window-toolbar` "renames the page from the ⋯ menu, whose page entries
  come first".

### tree-24 page-crud: Delete page
- scope: UI
- sees and does: the Delete dialog of 0.6 with the title. The object goes to the
  trash and the trash count grows. A pending save must not bring it back: stop
  the autosave of that page first.
- backend: `object::object_delete` `core/src/object.rs:612`. To port:
  `deletePage` `stores.svelte.ts:2133`.
- tests: `editor/page-crud-editor` "deletes the page from the ⋯ menu".

### tree-25 object-tree: Folders under the filter
- scope: UI
- sees and does: a folder shows when it is pinned or has a shown row. Delete
  folder needs a folder without objects, hidden ones included.
- backend: as tree-02 and tree-19.
- tests: `object-tree` "hides attachments again, and the folder holding only
  them"; unit test "counts hidden objects for Delete folder, shown rows for the
  badge".

## 5. Creating objects

### tree-26 object-creation: Created without a dialog
- scope: UI
- sees and does: a note "Untitled" opens in Write mode with the title text
  selected. A database "Untitled database" (one table, `Table`) and a canvas
  "Untitled canvas" open in their viewers with the title in an input, selected:
  `Enter` or leaving saves, `Escape` cancels. A view "Untitled view" becomes the
  active view and the Rename View dialog opens. Only a folder asks first.
- backend: `object::object_create_typed` `core/src/object.rs:936` for all four;
  `tree::folder_create` for a folder. To port: `h1TitleRange`
  `src/lib/h1-title.ts`, title editing of `src/lib/viewers/ViewerHeader.svelte`,
  `newPage`…`newView` `stores.svelte.ts:1978-2056`.
- tests: `object-creation` "asks for a folder name and makes nothing until it is
  confirmed", "makes an "Untitled view", shows it and lets it be named at once";
  `database-viewer-editing` "makes a new database from the New menu, its title
  ready to type"; `canvas-viewer` has the same for a canvas.

### tree-27 page-crud: Create page
- scope: UI
- sees and does: `Ctrl+N`, also over an open dialog, makes one note at once. From
  a folder it gets that path. While a view is shown it is also appended to that
  view (only notes; a new database or canvas is not).
- backend: `page::page_create_with_metadata` `core/src/page.rs:23` through
  `object_create_typed`.
- tests: `object-creation` "keeps Ctrl+N making a page and nothing else";
  `editor/page-crud-editor` "creates a page and writes its title to page.md".

### tree-28 object-creation: New menu
- scope: UI
- sees and does: toolbar button "+", tooltip "New…", disabled without a vault:
  Note, View, Database, Canvas, Folder. The folder menu has the three kinds with
  a place in the tree plus "New folder here".
- backend: tree-26.
- tests: `object-creation` "lists Page, View, Database, Canvas and Folder in the
  toolbar New menu".

### tree-29 desktop-tree-editing: Add menu on empty sidebar space
- scope: UI
- sees and does: the empty space menu of 0.5. The spec's New Page dialog no
  longer exists: a note is made at once.
- backend: tree-26.
- tests: `tree-editing` "adds an empty folder from the Add menu on empty sidebar
  space"; `object-creation` "lists the same kinds in the Add menu of empty
  sidebar space".

### tree-30 object-creation: Object kinds
- scope: UI
- sees and does: one fixed list in one order everywhere: Note, View, Database,
  Canvas, Folder.
- backend: labels from `ObjectType::table` `core/src/object.rs:130`. To port: the
  registry in `src/lib/object-kinds/`.
- tests: as tree-28 and tree-29.

### tree-31 object-creation: Commands for every kind
- scope: UI
- sees and does: the palette has "New note", "New view", "New database", "New
  canvas", "New folder", only with a vault open.
- backend: `src/lib/actions.ts` (command registry; palette area).
- tests: `object-creation` "makes a view from the "New view" command".

### tree-32 page-crud: Bidirectional Title Sync
- scope: UI
- sees and does: after a save, if the first `# ` line differs from the title, the
  title changes and the tree shows it. The page is not opened again if the person
  left it. Lists show the title of `meta.ttl`, never the text of the page.
- backend: `page::page_update_title` `core/src/page.rs:58`. To port:
  `extractTitle` `stores.svelte.ts:2210` and the call in
  `src/lib/PageEditor.svelte:291-296`. `extractTitle` takes the first line that
  starts with `# ` anywhere, also in a code block.
- tests: `editor/page-crud-editor`; `outside-objects` "shows the new title after
  a rename outside the app".

### tree-33 page-crud: Mandatory Title in Markdown
- scope: UI
- sees and does: a page saved without a first-level heading should get one with
  its title. **The old app does not do this** (11.1).
- backend: missing in core: `write_page_content` `core/src/object.rs:704` writes
  the text as it is. If wanted, it belongs there, for every client.
- tests: none.

## 6. The view switcher and the type filter

### tree-34 desktop-view-switcher: View selector above the tree
- scope: UI
- sees and does: a dropdown "Sidebar view": "All notes" first, then views by
  title (case ignored, then uuid). The list is read again when it opens. In a
  view every folder starts expanded and collapsing is not remembered. A view that
  does not load says "This view could not be loaded.", with the error as tooltip,
  and the default tree shows.
- backend: `view::view_list` `core/src/view.rs:316`, `view_get:418`. To port:
  `buildViewTree` `view-tree.ts:71`, `viewIdToShow:22`.
- tests: `object-creation` view cases.

### tree-35 desktop-view-switcher: Remembered choice
- scope: UI
- sees and does: the view is restored with the vault; a missing one gives "All
  notes" and the stored value is dropped.
- backend: `ui_settings::set_active_view` `core/src/ui_settings.rs:150`. To port:
  `restoreActiveView` `stores.svelte.ts:1721`.
- tests: unit tests in `view-tree.test.ts`; no e2e over a restart.

### tree-36 desktop-view-switcher: Special rows
- scope: UI
- sees and does: a missing object is a muted italic "Missing page". A query row
  shows "error: <text>" in red, or "<n> of <total>" when capped.
- backend: `view::view_get` `core/src/view.rs:418`, cap `:27`.
- tests: unit test "marks a missing page and shows the query note".

### tree-37 vault-views: Query nodes
- scope: UI
- sees and does: a query node is a folder of the found objects in result order,
  at most 137, evaluated on every read. An error stays in that node.
- backend: `view::view_get` needs a query runner. Today it is in
  `src-tauri/src/view.rs:24-37`, together with the lock that keeps index work
  apart (`IndexGate`). Port it; `view::pages_from_output` `core/src/view.rs:115`
  is shared.
- tests: core unit tests; no e2e.

### tree-38 object-creation: Rename and delete a view
- scope: UI
- sees and does: "⋯" beside the switcher, only for the person's own views: Rename
  view, Delete view, with the dialogs of 0.6. After a delete "All notes" is
  active. Also as commands "Rename view" and "Delete view".
- backend: `object::object_rename` `core/src/object.rs:907`, `view::view_delete`
  `core/src/view.rs:304`.
- tests: `object-creation` "renames and deletes a view from the view menu"; unit
  tests `view-crud.test.ts`.

### tree-39 object-tree: Type filter
- scope: UI
- sees and does: a button "Show types", only in "All notes", in the primary colour
  while a present type is hidden. Its checkbox menu stays open and lists the
  types present in the vault with plural names, in the order of core's table.
  Default hidden: Attachment, Memory.
- backend: `ui_settings::tree_hidden_types` `core/src/ui_settings.rs:130`,
  `set_tree_hidden_types:141`, `DEFAULT_HIDDEN_TYPES:56`. To port: `treeTypes`
  `stores.svelte.ts:1629`, `loadHiddenTypes:1638` (old names Product and Source
  mean Note).
- tests: `object-tree` "shows attachments once turned on, also after a reload".

### tree-40 sidebar-navigation: The hidden sidebar comes back at the left edge
- scope: UI
- sees and does: with the sidebar hidden, a pointer at x of 8 px or less slides it
  over the page in 150 ms, without a fade, below the toolbar, in its stored
  width. The page does not move. It leaves when the pointer passes its right
  edge. "Pinned" is `Ctrl+\`, which docks it.
- backend: none. To port: `src/routes/+layout.svelte:73-100`, `dockedWidths`
  `src/lib/layout.ts:109`.
- tests: `sidebar-edge-reveal` "reveals at the left edge and hides when the
  pointer leaves", "keeps a sidebar the person shows".

## 7. Trash

### tree-41 trash-view: The toolbar shows the trash and its count
- scope: UI
- sees and does: a Trash button beside the git indicator in every vault. A number
  when not empty; tooltip "Trash is empty", "Trash: 1 object", "Trash: <n>
  objects"; pressed while the view is open. The number is read again after any
  list or git change (300 ms wait), on a vault change and when the window gets
  focus.
- backend: `trash::list` `core/src/trash.rs:59`. To port:
  `src/lib/trash.svelte.ts` (54 lines), `trashCountText` in
  `src/lib/vault-history.ts`.
- tests: `vault-git-vault-history` "discards a new object into the trash, and the
  trash restores it".

### tree-42 trash-view: The trash view lists deleted objects
- scope: UI
- sees and does: in the main area: "Trash", "Empty trash" (only with entries),
  "Close"; newest first, each row with type, title and "deleted <when>" (just now,
  "<n> min ago", "<n> h ago", yesterday, "<n> days ago", then the date). Empty:
  "The trash is empty." A second click on the button, Close, opening an object or
  the vault history leaves it.
- backend: `trash::list` `core/src/trash.rs:59`. To port: `deletedTime` in
  `vault-history.ts`, `whenText` `src/lib/vault-info.ts:316`.
- tests: as tree-41; unit tests "trash".

### tree-43 trash-view: Restore puts an object back
- scope: UI
- sees and does: "Restore" / "Restoring…" without a question. Only the newest copy
  of an object has it; older ones say "older copy", tooltip "Restore brings back
  the newest copy of an object". Errors show in the view.
- backend: `trash::restore` `core/src/trash.rs:123`.
- tests: `vault-git-vault-history` "discards a new object into the trash, and the
  trash restores it".

### tree-44 trash-view: Empty trash removes everything for good
- scope: UI
- sees and does: "Empty the trash?", "<n> objects will be removed from the trash
  for good. This cannot be undone from Cerbo.", and with git " Versions already
  committed stay in the vault's history."; Cancel / Empty trash.
- backend: the daemon call `TrashEmpty` `core/src/rpc/mod.rs:1399`, handled by
  `cerboid/src/ops.rs:1517`, which also refuses during a sync conflict. Do not
  call `trash::empty` directly.
- tests: `vault-git-vault-history` "empties the trash only after a yes".

## 8. Temporary objects

All of these need a live daemon connection that is subscribed to the open vault.
Client logic to port: `src/lib/temporary.ts` (115 lines) and
`stores.svelte.ts:1113-1320`.

### tree-45 temporary-objects: Opens in the main area
- scope: UI
- sees and does: when an agent creates one, the open page is saved and the new
  object opens. A later change by the agent reloads it. The person edits it as
  any object and "back" returns to the page before.
- backend: event `TemporaryChanged` `core/src/rpc/mod.rs:797` (created, changed,
  saved, removed; handle one at a time, only for the open vault), `Subscribe:933`,
  `TemporaryList:1229`. Reads and writes of a temporary object must use its own
  store: port `ctx_for` `src-tauri/src/temporary.rs:14-27`.
- tests: `agent-temporary-objects` "opens what the agent made, with the bar and
  another background".

### tree-46 temporary-objects: Marked as temporary
- scope: UI
- sees and does: a bar above the object: "Temporary note" (or database, canvas),
  "It is not in your vault and is deleted when Cerbo closes.", Discard, Save to
  Vault / Saving…. Colours, light then dark: background #fffbeb / #1a1508, bar
  #fef3c7 / #2b210a, border #fcd34d / #713f12, text #92400e / #fcd34d
  (`src/app.css:47,177`).
- backend: none.
- tests: as tree-45.

### tree-47 temporary-objects: Temporary section in the sidebar
- scope: UI
- sees and does: "Temporary" with an hourglass above the tree, at most 40% of the
  height, hidden when empty, oldest first. Click opens. "⋯" or right click: Open,
  Save to Vault, Discard.
- backend: `TemporaryList` `core/src/rpc/mod.rs:1229`.
- tests: `agent-temporary-objects` "lists them in the Temporary section and not in
  the tree", "comes back to the note from its row; a long note scrolls".

### tree-48 temporary-objects: Save to Vault
- scope: UI
- sees and does: pending edits are saved first; then the object is an ordinary one
  with the same uuid, and bar, colours and row go. Failure: "Could not save to
  the vault: …", and it stays temporary.
- backend: `TemporarySave` `core/src/rpc/mod.rs:1232`.
- tests: `agent-temporary-objects` "Save to Vault makes it an object of the vault
  with the same uuid".

### tree-49 temporary-objects: Discard
- scope: UI
- sees and does: "Discard temporary object?", "“<title>” is deleted at once. It was
  never in your vault, so it cannot be restored." Then the object before it opens,
  else the first page. Failure: "Could not discard: …". Delete on a temporary
  object means Discard.
- backend: `TemporaryDiscard` `core/src/rpc/mod.rs:1234`.
- tests: `agent-temporary-objects` "Discard asks, then deletes it and shows what
  was open before".

### tree-50 application-lifecycle: Quit lists unsaved temporary objects
- scope: UI (delta of `temporary-objects`; the quit dialog itself is in the
  window area)
- sees and does: "One temporary object was not saved and will be deleted:" or "<n>
  temporary objects were not saved and will be deleted:", then rows with type,
  title and "Save to Vault", which becomes "Saved". Objects of other vaults show
  the vault's name. `Tab` walks all buttons, `Escape` dismisses. A long list
  scrolls and the buttons stay in view.
- backend: `TemporaryList` for every registered vault, `TemporarySave`.
- tests: `agent-temporary-objects` "Tab reaches every button of the prompt, Esc
  dismisses it", "saves one from the prompt, quits, and only the saved one is
  left".

### tree-51 temporary-objects: Gone when Cerbo closes
- scope: UI
- sees and does: nothing is left after a quit or a crash.
- backend: `temporary::clear` `core/src/temporary.rs:126`, called before the first
  window and at quit (`src-tauri/src/lib.rs:289,475`). It clears **every** vault's
  store, so starting cerbruno beside the old app deletes what the old app shows:
  decide who clears while both exist.
- tests: `agent-temporary-objects` "saves one from the prompt, quits, and only the
  saved one is left".

### tree-52 temporary-objects: A link to a temporary object that is gone
- scope: UI
- sees and does: "This temporary object is gone: it was deleted when Cerbo closed."
  For any other unknown id: "Nothing in this vault has the id <uuid>." The open
  object stays.
- backend: `temporary::was_temporary` `core/src/temporary.rs:166`.
- tests: none of its own.

### tree-53 temporary-objects: A window is needed
- scope: UI
- sees and does: nothing visible. The daemon counts connected windows; without a
  subscribed cerbruno window agents get a refusal.
- backend: `cerboid/src/server.rs:802,1516`; `ClientKind` `core/src/rpc/mod.rs:200`.
- tests: daemon tests.

### tree-54 temporary-objects: The agent knows the open object is temporary
- scope: UI (agent area sends the message; this area supplies the flag)
- sees and does: the note about what is open names it as temporary.
- backend: the state of tree-45.
- tests: none found in the e2e suite.

## 9. Neighbouring requirements that these specs contain

They overlap the editor and viewer areas. Build them there, once.

### tree-55 page-crud: Unified Editor Interface
- scope: UI (editor area)
- sees and does: Write and Preview modes, `Ctrl+E` toggles, `Escape` leaves Write.
  See the editor area for `i`, code colours, emoji and the file picker.
- backend: none in this area.
- tests: `page-navigation` "toggles edit and preview with Ctrl+E";
  `editor/write-mode`, `editor/page-preview`.

### tree-56 page-crud: Read page
- scope: UI
- sees and does: the page with its first heading as title; an error for an
  unknown uuid.
- backend: `page::page_read` `core/src/page.rs:33`. cerbruno does this today.
- tests: `editor/page-preview`, `page-view-clean`.

### tree-57 external-links: External link schemes open outside the app
- scope: UI (delta; preview, chat and canvas areas)
- sees and does: `http`, `https`, `mailto`, `tel`, `tg` go to the system handler;
  any other scheme, such as `file:`, opens nothing. In Write mode it takes
  `Ctrl` or the middle button.
- backend: to port the list in `src/lib/link-guard.ts:14`.
- tests: `editor/editor-links`.

### tree-58 external-links: Link address popover
- scope: UI (delta; every area that draws links)
- sees and does: hover or focus shows the address 6 px under the link, above it
  when there is no room, at least 8 px from the window edge. It takes no pointer
  events. Leaving, scrolling, pressing, `Escape` or losing the window hides it. No
  popover for an empty address or `#`.
- backend: none. To port: `src/lib/link-preview.ts`.
- tests: unit tests `link-preview.test.ts`; no e2e.

### tree-59 object-view-modes: View mode by default
- scope: UI (delta; canvas area)
- sees and does: a canvas opens read-only; `Ctrl+E` or the floating button switches.
- backend: none in this area.
- tests: `canvas-viewer` "opens in view mode and its zoom buttons work".

### tree-60 object-view-modes: Canvas zoom controls work
- scope: UI (delta; canvas area)
- sees and does: Zoom in, Zoom out, Fit view change the board.
- backend: none in this area.
- tests: `canvas-viewer` "opens in view mode and its zoom buttons work".

## 10. Shared: core or cerboid already does it

"Do not break" says what a careless client could get wrong.

| id | spec: requirement | scope | where | do not break |
|---|---|---|---|---|
| tree-61 | object-tree: Folder rename moves every object | SHARED | `core/src/page.rs:126` | call it once, never move objects one by one |
| tree-62 | object-types: The object types | SHARED | `core/src/object.rs:130` | take labels and order from the table |
| tree-63 | object-types: Diffable types | SHARED | `core/src/object.rs:130` | used by the git area |
| tree-64 | object-types: A legacy web page reads as a Note | SHARED | `core/src/object.rs` (type parsing) | no Source type in the UI |
| tree-65 | object-trash: Delete moves objects to trash | SHARED | `core/src/object.rs:612` | never remove files yourself |
| tree-66 | object-trash: Trash entries are uniquely named and identifiable | SHARED | `core/src/object.rs:643` | |
| tree-67 | object-trash: Trash is excluded from all vault operations | SHARED | core index and lists | the watcher must watch `vault/`, not `trash/` |
| tree-68 | object-trash: Read-only objects cannot be deleted | SHARED | stale, see 11.1 | |
| tree-69 | object-trash: Trash retention is user-controlled | SHARED | `core/src/trash.rs:110` | never empty it without the dialog |
| tree-70 | object-trash: The trash list names each object's type | SHARED | `core/src/trash.rs:59` | |
| tree-71 | object-trash: Emptying the trash | SHARED | `cerboid/src/ops.rs:1517` | through the daemon only |
| tree-72 | object-trash: Restore from trash | SHARED | `core/src/trash.rs:123` | |
| tree-73 | vault-tree-layout: Tree layout file | SHARED | `core/src/tree.rs:156` | show the error, do not write over a broken file |
| tree-74 | vault-tree-layout: Display order of a folder's children | SHARED | `core/src/tree.rs:362` | same order if rows are built in cerbruno |
| tree-75 | vault-tree-layout: Default name order | SHARED | `core/src/tree.rs:416` | use `compare_names`, not a kit comparison |
| tree-76 | vault-tree-layout: Pinned folders | SHARED | `core/src/tree.rs:459` | |
| tree-77 | vault-tree-layout: Folder delete | SHARED | `core/src/tree.rs:471` | |
| tree-78 | vault-tree-layout: Set a folder's order | SHARED | `core/src/tree.rs:494` | send the whole order, hidden objects included |
| tree-79 | vault-tree-layout: Folder rename keeps the layout | SHARED | `core/src/page.rs:126` | |
| tree-80 | vault-tree-view: Default view object | SHARED | `core/src/tree.rs:94` | |
| tree-81 | vault-tree-view: Default view file is checked | SHARED | `core/src/tree.rs` | show the error |
| tree-82 | vault-tree-view: Default view shows every page | SHARED | `core/src/tree.rs:362` | the type filter hides rows, the layout never does |
| tree-83 | vault-tree-view: Written on first layout change | SHARED | `core/src/tree.rs` | opening a vault writes nothing in the layout |
| tree-84 | vault-tree-view: Default view is protected | SHARED | `core/src/tree.rs:118` | offer no Rename or Delete for it |
| tree-85 | vault-tree-view: No tree.toml | SHARED | core vault opening | open the vault through the same core path; e2e `leftover-tree-toml` |
| tree-86 | vault-views: View object | SHARED | `core/src/view.rs:254` | |
| tree-87 | vault-views: View tree file | SHARED | `core/src/view.rs:36` | |
| tree-88 | vault-views: Validation on write | SHARED | `core/src/view.rs:277` | show the error |
| tree-89 | vault-views: Default view | SHARED | `core/src/view.rs:316` | |
| tree-90 | vault-views: Dangling page references | SHARED | `core/src/view.rs:418` | do not clean the view yourself |
| tree-91 | vault-views: Membership triples | SHARED | `core/src/view.rs:254,277` | e2e `views-in-backlinks` |
| tree-92 | page-virtual-path: Move page to a virtual path | SHARED | `core/src/page.rs:99` | |
| tree-93 | page-virtual-path: Rename a folder prefix | SHARED | `core/src/page.rs:126` | show `failed` |
| tree-94 | page-virtual-path: Moves are visible to the semantic index | SHARED | `core/src/page.rs:106` | keep index work in one queue |
| tree-95 | page-virtual-path: Desktop commands for moving pages and renaming folders | SHARED | `core/src/page.rs:99,126` | cerbruno calls core, no command layer |
| tree-96 | page-crud: List pages | SHARED | `core/src/page.rs:222` | memories are left out of pages |
| tree-97 | page-crud: Write page content | SHARED | `core/src/page.rs:43` | cerbruno uses it today |
| tree-98 | temporary-objects: Creating a temporary object | SHARED | `cerboid/src/server.rs:1445-1530` | |
| tree-99 | temporary-objects: Tools work on a temporary object by UUID | SHARED | `cerboid/src/server.rs:1445-1530` | |
| tree-100 | temporary-objects: Not part of the vault | SHARED | store outside the vault, `core/src/temporary.rs:27` | leave them out of search, the link picker and the tree |
| tree-101 | temporary-objects: Never committed or synced | SHARED | `core/src/temporary.rs:27` | |
| tree-102 | temporary-objects: The agent is told when to use one | SHARED | cerboid guides | |

## 11. Out of scope

| id | spec: requirement | scope | reason |
|---|---|---|---|
| tree-103 | object-tree: Object tree on a phone | OUT | phone |
| tree-104 | object-creation: New menu on a phone | OUT | phone |
| tree-105 | vault-tree-view: Migrate refuses a root tree.toml | OUT | CLI (`cerbo migrate`) |
| tree-106 | vault-views: Not part of the symlink tree | OUT | CLI (`cerbo symlink`) |
| tree-107 | page-crud: Resolve UUID to path | OUT | CLI (`cerbo resolve`) |
| tree-108 | external-links: Telegram links are allowed by the desktop shell | OUT | webview only (navigation guard, opener scope); the behaviour is tree-57 |

Phone scenarios inside other requirements (trash view, temporary objects, quit
dialog, edge reveal) are out as well.

### 11.1 Where a spec and the old app differ

1. **Mandatory title (tree-33) is not implemented.** Nothing in core or the
   editor adds a missing heading; only a comment in the editor speaks of it.
2. **Read-only objects cannot be deleted (tree-68) is stale.** There is no
   read-only type and `object_delete` has no such check; object-types and
   page-crud say the opposite. It also names an old folder layout.
3. **The New Page dialog** of desktop-page-tree and desktop-tree-editing does not
   exist. object-creation and page-crud replace it.
4. **The delete text is wrong.** It says "permanently delete" and "note" for every
   type, while the object goes to the trash. Suggested for cerbruno: say that it
   goes to the trash and name the type.
5. "folder is not empty: … (3 pages)": the code says "objects", not "pages".
6. object-tree wants Move up and Move down on every object row; rows found by a
   query have none, which is right because they have no stored place.
7. **Multi-select does not exist** in the old app or in any of these specs, though
   the area was described with it. Rune's tree can do it; it would be a new
   feature with its own spec.
8. In the two active changes, the tasks for the full e2e run and the nix build are
   not ticked.

## 12. Behaviour in the code but in no spec of this area

- tree-109: opening a vault creates a page "Index" when it has no pages, then opens the last
  page, else "Index", else the first (`stores.svelte.ts:683-755`).
- tree-110: "Reveal in tree" (command and ⋯ menu) shows the sidebar and scrolls to the open
  page.
- shell-180: errors show as a banner for 5 seconds (`setError` `stores.svelte.ts:2396`).
- Writes to one vault run one after another (`vaultWrite` `stores.svelte.ts:2112`).
  No id: it is how the app works, not what a person does with it.
- tree-111: the sidebar is resized by its edge: 200 to 600 px, default 260, and the editor
  keeps at least 360 px. The width is stored (0.8).
- Right click guard of 400 ms (part of tree-17); ghost label; dashed root zone (part
  of tree-15).
- "older copy" in the trash view (part of tree-42).
- tree-112: guide-file warnings raised by a change are shown in the window
  (`src-tauri/src/lib.rs:88-113`, `guide::collecting_warnings`).
- tree-113: the filter button changes colour while something is hidden.

## 13. Logic that lives outside core and cerboid

| Where | Lines | What |
|---|---|---|
| `src-tauri/src/index.rs:217-446` | ~230 | watcher and list-change worker |
| `src-tauri/src/view.rs:24-37` | 14 | query runner for views, with the index lock |
| `src-tauri/src/temporary.rs:14-38` | 25 | choice of the temporary store, clear at start and quit |
| `src-tauri/src/lib.rs:88-113` | 26 | guide-file warnings |
| `src-tauri/src/agent.rs` | 1059 | daemon connection and events, shared with the agent area |
| `src/lib/page-tree.ts` | 497 | rows, keys, placement |
| `src/lib/view-tree.ts` | 302 | rows and edits of a view |
| `src/lib/tree-drag.ts` | 59 | drop zones |
| `src/lib/tree-menu.ts` | 54 | row menu |
| `src/lib/virtual-path.ts` | 57 | suggestions and keys; the rules are in core |
| `src/lib/temporary.ts` | 115 | lists, texts, event parsing |
| `src/lib/stores.svelte.ts:1084-1320,1595-2205` | ~850 | order of steps of every action |

These TypeScript modules are mostly pure functions with unit tests. Port the tests
with them: they fix the rules more exactly than the specs do.

## 14. e2e cases cerbruno needs that the old suite lacks

Drag inside a view; drop below the tree; Add to view and Remove from view; missing
and query rows; Copy link; collapsed folders and active view after a restart;
`Tab`, `m` and `r` in the tree; Reveal in tree; a link to a gone temporary object;
the link popover.
