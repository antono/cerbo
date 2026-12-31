# Inventory: sidebar tree, views, object creation, trash, temporary objects

Source of truth for porting this area to relm4 / libadwaita. Paths are
repo-relative. Specs are `openspec/specs/<name>/spec.md`, e2e specs are
`e2e/specs/<path>.e2e.ts`. "Preview" means the page is shown, not edited, and no
text input has focus. Where spec and code differ the table follows the **code**;
the differences are collected in section 1.10.

In short, for a non-technical reader: this is the left panel of the app (the
folder tree), plus the ways to make, move, name, delete and restore things in it.

Weight: 1 = small, 2 = medium, 3 = large or central. Files without a directory
are in `src/lib/`.

## 1. Features

### 1.1 Tree rows

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| tree-01 | Folders derived from paths | A folder row exists for every prefix of a shown object's `virtualPath` and for every pinned folder (and its ancestors). `notes/rust` gives rows `notes`, `rust`. An unpinned folder vanishes with its last object | desktop-page-tree: Sidebar renders pages as a tree | page-tree.ts, PageList.svelte | vault/page-tree | 3 | port |
| tree-02 | Default order | Folders before objects; each group by `compare_names` (case-insensitive, digit runs by value: "2" before "10", ties by code point), equal titles by uuid | vault-tree-layout: Default name order | page-tree.ts `compareNames`, `buildPageTree` | vault/tree-editing | 2 | port |
| tree-03 | Stored order wins | Children named in `order[<parent>]` come first in list order (folder key `name/`, object key uuid; root parent is `""`); unlisted ones follow in default order; unknown keys are ignored | vault-tree-layout: Display order of a folder's children | page-tree.ts | vault/tree-editing | 2 | port |
| tree-04 | Pinned folders stay empty | A folder in `pinned` is shown with no children | vault-tree-layout: Pinned folders | page-tree.ts | vault/tree-editing, vault/leftover-tree-toml | 1 | port |
| tree-05 | All object types are rows | Note, Memory, Database, Canvas, Ontology, Attachment. Views never are | object-tree: Tree lists every object but views | stores.svelte.ts `loadPages`, page-tree.ts | vault/object-tree | 2 | port |
| tree-06 | Fallback when objects do not load | `object_list` fails: the tree is built from `page_list` alone. `tree_layout` fails: empty layout and the error is shown | object-tree; vault-tree-layout | stores.svelte.ts | none | 1 | port |
| tree-07 | Object row look | Type icon + title, indent 0.75rem + depth x 0.875rem; the title ellipsizes. Icons: Note FileText, Memory Brain, Database, Canvas Waypoints, Ontology BookA, View ListTree, Attachment Paperclip, image FileImage, PDF FileText | object-tree: Object rows | PageList.svelte, object-icons.ts | vault/object-tree-memory-links | 2 | port |
| tree-08 | Folder row look | Chevron, open/closed folder icon, last path segment; indent 0.5rem + depth x 0.875rem; tooltip = full path | desktop-page-tree: Sidebar renders pages as a tree | PageList.svelte | vault/page-tree | 1 | port |
| tree-09 | Accessible tree | Tree name "Page tree"; rows have role tree item, level = depth+1, expanded and selected states. A non-Note row also announces ", <type>", e.g. ", Agent memory", ", Image" | object-tree: Object rows | PageList.svelte, object-label.ts | vault/object-tree | 2 | port |
| tree-10 | Active row | The row whose uuid is the shown object (viewer object, else open page) is highlighted; in a view every occurrence is. It scrolls into view (nearest edge) when the open page changes, not on collapse or expand | desktop-page-tree: Sidebar renders pages as a tree | PageList.svelte | vault/page-tree, vault/object-tree | 2 | port |
| tree-11 | Click opens | Click on an object row opens it by the open rule in 1.4; click on a folder row toggles it; click on a missing row does nothing | object-tree: Object rows | PageList.svelte `openRow` | vault/object-tree | 2 | port |
| tree-12 | Stray clicks ignored | A click within 400 ms of a context menu opening, or the click ending a drag, does nothing. In GTK only the drag part is needed if gestures claim the sequence | none | PageList.svelte | indirectly vault/tree-editing | 1 | port (drag part) |
| tree-13 | Hover buttons, folder | Shown on hover, default tree only: "New note here", "Rename folder" (tooltips) | desktop-page-tree: Folder actions | PageList.svelte | none | 1 | port |
| tree-14 | Hover buttons, object | Shown on hover, default tree only: "Move to…", "Rename", "Delete" (tooltips) | desktop-page-tree: Page rows keep their actions | PageList.svelte | vault/page-tree | 1 | port |
| tree-15 | Empty tree | "No pages yet." once loading is done and there is no row | none | PageList.svelte | none | 1 | port |
| tree-16 | Refresh after changes | Every create, move, rename, delete, order or folder change reloads pages, objects, layout and the active view once, then rebuilds; the open object stays active | desktop-page-tree: Tree refreshes after every change | stores.svelte.ts | vault/page-tree, vault/tree-editing | 2 | port |
| tree-17 | Changes made outside | Objects created, renamed or removed by the CLI, an agent or git appear within about a second (event `vault-objects-changed`) and links are re-resolved | desktop-page-tree (stronger than its scenarios) | src-tauri/src/index.rs, stores.svelte.ts | vault/outside-objects | 3 | port |
| tree-18 | Saving text does not reload lists | Autosaving a body with no metadata change sends no list-changed event | none | src-tauri/src/index.rs | vault/outside-objects "does not reload the lists" | 2 | port |
| tree-19 | Touch long press opens the row menu | Rows have no hover buttons on touch | object-tree: Object tree on a phone | PageList.svelte | none | 1 | skip (touch only) |

### 1.2 Collapse, reveal, type filter

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| tree-20 | Collapse and expand | By click, Enter, Space, h/l, Left/Right; hides all descendants | desktop-page-tree: Folders expand and collapse | PageList.svelte | vault/page-tree | 2 | port |
| tree-21 | Collapsed state kept | Per vault in `ui.toml` `[collapsedFolders]`; only collapsed paths are stored, so new folders start expanded; at vault open paths that name no folder are dropped | desktop-page-tree: Folders expand and collapse | stores.svelte.ts, core/src/ui_settings.rs | none | 2 | port |
| tree-22 | Rename carries the state | A renamed or moved folder and its subfolders keep their collapsed state under the new path | desktop-page-tree: Folder actions | page-tree.ts `carryCollapsed` | none | 1 | port |
| tree-23 | Opening a page reveals it | Every ancestor folder expands and this is persisted. Default tree only; not for viewer objects, memories or temporary pages | desktop-page-tree: Opening a page reveals it | stores.svelte.ts `revealPage` | none | 2 | port |
| tree-24 | Reveal a folder / "Reveal in tree" | Shows the sidebar, expands ancestors, focuses and scrolls to the folder row with a "revealed" highlight, cleared when focus moves to another row or another page opens. The action "Reveal in tree" does it for the open object | desktop-window-toolbar | actions.ts, PageList.svelte | none | 1 | port |
| tree-25 | Filter button | "Show types" (tooltip and accessible name) beside the view selector; accent colour while a type present in the vault is hidden; absent in an own view | object-tree: Type filter | ViewSwitcher.svelte | vault/object-tree | 1 | port |
| tree-26 | Filter menu | Check items with core's plural labels, only types present, in core table order without View (Note, Memory, Database, Canvas, Ontology, Attachment). Toggling keeps the menu open; Escape closes | object-tree: Type filter | ViewSwitcher.svelte, RowMenu.svelte | vault/object-tree | 2 | port |
| tree-27 | Filter default and persistence | Attachment and Memory hidden in a vault never filtered; an empty saved list means "show all"; saved at once per vault and kept over restart | object-tree: Attachments and agent memories hidden by default | stores.svelte.ts, core/src/ui_settings.rs | vault/object-tree | 2 | port |
| tree-28 | Folders under the filter | An unpinned folder holding only hidden objects is not shown | object-tree: Folders under the filter | page-tree.ts | vault/object-tree | 1 | port |
| tree-29 | Hidden content blocks delete | "Delete folder" is absent when hidden objects are inside (`objectCount > 0`) | object-tree: Hidden content blocks delete | page-tree.ts, PageList.svelte | none | 1 | port |

### 1.3 Keyboard in the tree

Active while a tree row has focus and no text input does. A recognised key is
always consumed, so the preview never scrolls behind it. Letters fall back to
the physical key on a non-Latin layout.

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| tree-30 | Next / previous row | Down, j, J, Tab and Up, k, K, Shift+Tab; wraps at both ends; skips rows in collapsed folders; moves focus only, opens nothing | sidebar-navigation: Sidebar Arrow Navigation, Sidebar Tab Cycle, Vim-style Sidebar Navigation | PageList.svelte, page-tree.ts `treeKeyAction` | vault/tree-editing, vault/page-tree | 2 | port |
| tree-31 | Left / h | Expanded folder: collapse. Otherwise focus the parent folder; at the root nothing | sidebar-navigation: Folder rows respond to Enter, Space and arrows | page-tree.ts | vault/page-tree | 1 | port |
| tree-32 | Right / l | Collapsed folder: expand. Expanded: focus its first child. Object row: nothing | same | page-tree.ts | vault/page-tree | 1 | port |
| tree-33 | Enter / Space | Enter toggles a folder or opens an object; Space toggles a folder and does nothing on an object | same | page-tree.ts | none | 1 | port |
| tree-34 | r | Folder: Rename Folder dialog (not in a view). Object: rename dialog. No row: the current page | keyboard-shortcuts | PageList.svelte | vault/window-toolbar (menu path) | 1 | port |
| tree-35 | m | Folder: Rename Folder dialog (not in a view). Object: Move dialog. No row: the current page | sidebar-navigation: Move shortcut in the sidebar | PageList.svelte | vault/new-page-helpers | 1 | port |
| tree-36 | Delete / Backspace | Object: delete confirmation. Folder: nothing. In a view: removes the node from the view at once, with no confirmation | desktop-view-switcher: Editing inside a view | PageList.svelte | none | 1 | port |
| tree-37 | Alt+Up / Alt+Down | Also Alt+k / Alt+j. Moves the row one place among its siblings and saves the parent's order; focus stays on the row; nothing at the ends. Other Alt, Ctrl, Super combinations are left to the app | desktop-tree-editing: Move a row with the keyboard | PageList.svelte, page-tree.ts `moveBy` | vault/tree-editing | 2 | port |
| tree-38 | Shift+J / Shift+K | In preview: open the next / previous object of the visible rows, wrapping, starting from the shown object. Skips folders, missing rows and objects that would open in another app | desktop-view-switcher: Next page in a view | actions.ts, page-tree.ts `steppableUuids` | vault/page-navigation, vault/attachment-viewers | 2 | port |

### 1.4 Opening objects and history

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| tree-39 | Open rule | First match: in page list -> editor; a viewer exists -> viewer; Memory -> page editor; Attachment -> system application; View -> shown in the sidebar, the page stays; else missing | object-tree: Object rows | cerbo-open.ts | vault/object-tree, vault/object-tree-memory-links | 2 | port |
| tree-40 | Missing object text | "Nothing in this vault has the id <uuid>.", or for a gone temporary object "This temporary object is gone: it was deleted when Cerbo closed." | temporary-objects: A link to a temporary object that is gone | stores.svelte.ts, temporary.ts | none | 1 | port |
| tree-41 | Back and forward | Alt+Left / Alt+Right over opened objects of all kinds; opening something new drops forward steps; the same object is not pushed twice in a row; steps that no longer open are skipped; not while typing | desktop-uuid-page-navigation; keyboard-shortcuts | nav-history.ts | vault/page-navigation, vault/canvas-viewer | 2 | port |
| tree-42 | Page restored at vault open | Last page by uuid; else the page titled "Index"; else the first; a vault with no page gets a new "Index" | desktop-uuid-page-navigation: Vault open restores last page by uuid | stores.svelte.ts `openVault` | vault/vault-open | 2 | port |
| tree-43 | Error toast | Errors of tree actions show in a toast that closes after 5 s or by "Dismiss" | none | stores.svelte.ts `setError` | none | 1 | port |

### 1.5 Context menus

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| tree-44 | Object row menu | In order: Open, Add to chat context, Move to…, Rename, Copy link, Move up, Move down, one "Add to view: <title>" per own view, Delete (destructive style). For a Memory, database etc. the same | object-tree: Object row actions; desktop-tree-editing: Row menu order and folder entries | PageList.svelte | vault/tree-editing, vault/object-tree | 3 | port |
| tree-45 | Add to chat context | Adds the object as a context chip of the agent composer and shows the Agent tab | object-tree: Add an ontology to the chat context | PageList.svelte | covered in the agent area | 1 | port |
| tree-46 | Copy link | Clipboard gets `[title](cerbo:///uuid)` with link text escaped; failure: "Copy link failed: <error>" | object-tree: Copy an object link | link-picker.ts `insertionFor` | none | 1 | port |
| tree-47 | Folder menu | "New note here", "New database here", "New canvas here", "New folder here", Rename folder, Move up, Move down, and Delete folder only if it holds no object at all. No "New view here" | desktop-tree-editing: Row menu order and folder entries; object-creation: New menu | PageList.svelte, object-kinds/menu.ts | vault/object-creation, vault/tree-editing | 2 | port |
| tree-48 | Delete folder | Removes it at once with no confirmation (it is empty) and unpins it. Core errors: "folder is not empty: X (N objects)", "folder not found: X" | vault-tree-layout: Folder delete | stores.svelte.ts, core/src/tree.rs | vault/tree-editing | 1 | port |
| tree-49 | Empty space menu | Right click below the rows, default tree only: New note, New view, New database, New canvas, New folder. In an own view no menu | desktop-tree-editing: Add menu on empty sidebar space | PageList.svelte | vault/object-creation, vault/tree-editing | 1 | port |
| tree-50 | Disabled ends | "Move up" is disabled on the first sibling, "Move down" on the last | desktop-tree-editing: Row menu order and folder entries | PageList.svelte | none | 1 | port |
| tree-51 | Menu behaviour | First enabled item focused; Down/j and Up/k wrap and skip disabled items; Enter runs; Escape, outside click, window blur or resize closes; stays inside the window with a 4 px margin; hotkey hint at the right | desktop-tree-editing | RowMenu.svelte | all specs using menus | 2 | port |

### 1.6 Drag and drop

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| tree-52 | Drag start | Primary button, pointer travels more than 4 px; not from a hover button. A label with the title follows the pointer (+12, +8), the row is at 50% opacity, the cursor is "grabbing" | desktop-tree-editing: The drag needs movement | PageList.svelte, tree-drag.ts | vault/tree-editing | 2 | port |
| tree-53 | Drop zones | Object: upper half before, lower half after. Folder: top 25% before; middle inside, last; bottom 25% inside first if expanded with children, else after | desktop-tree-editing: Drag places a row before, after or inside | tree-drag.ts `dropZone` | vault/tree-editing | 3 | port |
| tree-54 | Drop indicator | 2 px line at the row edge starting at its indent, or the folder highlighted with an inset border. None where the drop is refused or changes nothing | same | PageList.svelte | vault/tree-editing | 2 | port |
| tree-55 | Move and order in one drop | Moves the object or folder if the parent differs, then writes the parent's order; one reload; the parent is revealed | desktop-tree-editing: Move and place in one drop | stores.svelte.ts `placeRow` | vault/tree-editing | 2 | port |
| tree-56 | Folder drag | Moves the whole prefix; a same-named folder at the target is merged; dropping into itself or a descendant is refused | desktop-tree-editing: Drag a folder, A folder cannot go inside itself | page-tree.ts `placement` | vault/tree-editing | 2 | port |
| tree-57 | Drop below the tree | The rest of the sidebar (at least 1.5rem) is a zone: last at the root. While dragging it reads "Drop here to move to the root", in a view "Drop here to move to the end" | desktop-tree-editing: Drop below the tree | PageList.svelte | none | 1 | port |
| tree-58 | Cancel | Escape or the window losing focus cancels; nothing changes | desktop-tree-editing: Escape cancels a drag | PageList.svelte | vault/tree-editing | 1 | port |

### 1.7 Dialogs of the tree

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| tree-59 | Move dialog | Heading "Move Page" (all types); "Page:" title; "Now in:" path or "(root)"; field "Move to (empty = root)" with the current path selected; button "Move", then "Moving…". Enter confirms; unchanged path closes; empty = root | desktop-page-tree: Move page dialog | MovePageDialog.svelte | vault/page-tree, vault/object-tree | 2 | port |
| tree-60 | Path suggestions | Placeholder `notes/rust`. Existing folders whose path starts with the text (case-insensitive), without the exact one, at most 8. Down/Up cycle; Tab takes the highlighted, else the first; Enter takes only a highlighted one, else closes the list and confirms; Escape closes the list first, then the dialog; click takes | desktop-page-tree: Suggestions list existing folders, Keyboard flow | VirtualPathInput.svelte, virtual-path.ts | vault/tree-editing (indirect) | 2 | port |
| tree-61 | Path validation | Live, disables the button: "NUL byte", "leading or trailing slash", "empty segment (double slash)", "dot or dotdot segment" | desktop-page-tree: Invalid path is blocked in the dialog | virtual-path.ts | none | 1 | port |
| tree-62 | Backend error stays | A failed move, create or rename shows the core error in the dialog, which stays open | desktop-page-tree: Backend error is shown | the dialogs | vault/tree-editing | 1 | port |
| tree-63 | New Folder dialog | "New Folder", field "Folder path", prefilled `<folder>/` with the caret at the end; hint "The folder stays in the sidebar while empty, until you delete it."; "Create", then "Creating…"; disabled when empty or invalid. The folder is pinned and its parent revealed. Existing: "folder already exists: X" | desktop-tree-editing: New folder dialog | NewFolderDialog.svelte | vault/tree-editing, vault/object-creation | 2 | port |
| tree-64 | Rename Folder dialog | "Rename Folder", "Folder:" full path, field "New name" with the last segment selected; empty: "name must not be empty"; hint "Every page under X moves to Y."; a slash is allowed and makes deeper folders; unchanged closes; "Rename", then "Renaming…" | desktop-page-tree: Folder actions | RenameFolderDialog.svelte | vault/page-tree | 2 | port |
| tree-65 | Folder rename moves all types, reports failures | Every object under the prefix moves, order and pins follow. Partial failure: "N pages could not be moved: uuid: err; …" | object-tree: Folder rename moves every object; vault-tree-layout: Folder rename keeps the layout | stores.svelte.ts, core/src/page.rs | vault/page-tree | 1 | port |
| tree-66 | Rename Page dialog | "Rename Page", "Current Title:", field "New Title" selected; Enter confirms (no button), Escape closes; "Renaming..." | page-crud | RenamePageDialog.svelte | vault/window-toolbar | 1 | port |
| tree-67 | Rename Object dialog | "Rename View" or "Rename <Type>", field "Name" selected, buttons Cancel and Rename; an attachment keeps its file | object-tree: Rename an attachment; object-creation: Rename and delete a view | RenameObjectDialog.svelte | vault/object-tree, vault/object-creation | 1 | port |
| tree-68 | Delete confirmation | Title "Delete note?" for every type; text `This will permanently delete "<title>" and all its assets.`; "Delete", then "Deleting…". The object goes to the vault trash. If it was open, the first page of the list opens, or the empty state | object-trash: Delete moves objects to trash | DeletePageDialog.svelte, stores.svelte.ts | editor/page-crud-editor, vault/responsive-layout | 2 | port |
| tree-69 | Confirmation keyboard | Cancel is selected first; arrows switch buttons; Enter runs the selected one; Escape cancels; other keys do not reach the app | keyboard-shortcuts | ConfirmationDialog.svelte | vault/window-toolbar | 1 | port |

### 1.8 Object creation and views

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| tree-70 | Toolbar New menu | Button "New…" lists Note (hint Ctrl+N), View, Database, Canvas, Folder in this order; disabled without a vault. Ontology is not creatable here | object-creation: New menu | WindowToolbar.svelte, object-kinds/ | vault/object-creation | 2 | port |
| tree-71 | New note | Ctrl+N anywhere, also over a dialog; no dialog. Title "Untitled", file at the root or the clicked folder, opens in write mode with the H1 text "Untitled" selected so typing names it | object-creation: Created without a dialog | stores.svelte.ts `newPage` | vault/new-page-helpers, editor/page-crud-editor | 3 | port |
| tree-72 | New note in an own view | The note is made at the vault root and also appended to the end of that view | object-creation | stores.svelte.ts | none | 1 | port |
| tree-73 | New database / canvas | "Untitled database" / "Untitled canvas", opens in its viewer with the title ready to type. Not added to the active view | object-creation: Created without a dialog, New canvas | stores.svelte.ts | vault/canvas-viewer | 2 | port |
| tree-74 | New view | "Untitled view" is created, becomes the active view, and Rename View opens with the title selected; Escape keeps the name | object-creation: Created without a dialog | stores.svelte.ts `newView` | vault/object-creation | 2 | port |
| tree-75 | New <kind> commands | Palette: "New note", "New view", "New database", "New canvas", "New folder"; also found by synonyms such as "create note", "new page" | object-creation: Commands for every kind | actions.ts, object-kinds/ | vault/object-creation, vault/command-palette | 1 | port |
| tree-76 | View selector | Dropdown "Sidebar view" above the tree: "All notes" first, then own views by title; the list is re-read when it opens; if the active view is gone, All notes is shown | desktop-view-switcher: View selector above the tree | ViewSwitcher.svelte | vault/object-creation, vault/views-in-backlinks | 2 | port |
| tree-77 | Remembered view | Per vault in `ui.toml` `[activeViews]`; no entry = All notes; a stale id is removed at vault open | desktop-view-switcher: Remembered choice | stores.svelte.ts | vault/views-in-backlinks | 1 | port |
| tree-78 | View menu | "View menu" button, only for an own view: "Rename view", "Delete view" (destructive). The default view has neither | object-creation: Rename and delete a view; vault-tree-view: Default view is protected | ViewSwitcher.svelte | vault/object-creation | 1 | port |
| tree-79 | Delete view | "Delete view?", `"<title>" goes to the trash. Its pages stay in the vault.`; the sidebar returns to All notes | object-creation: Rename and delete a view | DeleteViewDialog.svelte | vault/object-creation | 1 | port |
| tree-80 | View error | "This view could not be loaded." with the error as tooltip | desktop-view-switcher | ViewSwitcher.svelte | none | 1 | port |
| tree-81 | View tree | Shows the view's own folders, objects and queries in stored order, no name sort. An object may stand in several places. View folders start expanded and their state is not saved | desktop-view-switcher: Other view shows its own structure | view-tree.ts `buildViewTree` | vault/views-in-backlinks | 3 | port |
| tree-82 | Query node | Folder-like row with a search icon; children are at most 137 objects, not editable or draggable. Note at the right: `<shown> of <total>` when capped, `error: <text>` in red | vault-views: Query nodes; desktop-view-switcher: Special rows | view-tree.ts, core/src/view.rs | none | 2 | port |
| tree-83 | Missing row | "Missing page", crossed icon, italic, muted; does not open; menu only Move up, Move down, Remove from view | desktop-view-switcher: Special rows | PageList.svelte | none | 1 | port |
| tree-84 | Row menus in a view | Object: Open, Add to chat context, Move to…, Rename, Copy link, Move up, Move down, Remove from view, "Add to view: …" (other own views), Delete. Folder or query: only Move up, Move down, Remove from view. Query children have no order or remove entries | desktop-view-switcher: Object actions inside a view | PageList.svelte | none | 2 | port |
| tree-85 | Edit a view by drag and keys | Same zones, but a query node takes only before/after. Changes only the view file: virtual paths and other views stay | desktop-view-switcher: Editing inside a view | view-tree.ts `dropViewNode` | none | 3 | port |
| tree-86 | Add to view | Appends an object node at the end of the chosen view's root; may add a duplicate | desktop-view-switcher: Add a canvas to another view | stores.svelte.ts `addObjectToView` | none | 1 | port |
| tree-87 | View opened from backlinks | Clicking a view entry in the Links panel shows that view; the page stays open | vault-views | stores.svelte.ts | vault/views-in-backlinks | 1 | port |
| tree-88 | Old `tree.toml` | Vault open moves a root `tree.toml` into the default view's `view.toml` and deletes the file | vault-tree-view: No tree.toml | src-tauri/src/lib.rs, core layout_migration | vault/leftover-tree-toml | 1 | port |
| tree-89 | New menu in the phone drawer | `drawer-new` in the tree drawer | object-creation: New menu on a phone | PanelOverlay.svelte | vault/object-creation | 1 | skip (phone layout; revisit if a narrow window is in scope) |

### 1.9 Sidebar panel, trash, temporary objects

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| tree-90 | Show / hide the sidebar | Ctrl+\\ or the toolbar toggle; labels "Hide page tree" / "Show page tree"; pressed state; kept over restart | desktop-window-toolbar: Panel toggles | actions.ts, src/routes/+layout.svelte | vault/window-toolbar | 1 | port |
| tree-91 | Resize | Drag the edge, 200 to 600 px, the editor keeps at least 360 px; saved on release | desktop-responsive-layout | src/routes/+layout.svelte | none | 1 | port |
| tree-92 | Edge peek | Sidebar hidden and the mouse at x <= 8: the full tree slides in over the page (150 ms, stored width, from the toolbar to the window bottom); the page does not reflow; it hides when the pointer passes its right edge. Ctrl+\\ while peeking docks it | sidebar-navigation: The hidden sidebar comes back at the left edge | src/routes/+layout.svelte | vault/sidebar-edge-reveal | 2 | port |
| tree-93 | No vault | "Add a vault to get started." and "Add Vault" | vault-management | src/routes/+layout.svelte | none | 1 | port |
| tree-94 | Tree drawer | Overlay tree in the narrow layout | desktop-responsive-layout | PanelOverlay.svelte | vault/responsive-layout | 2 | skip (phone layout; `adw::OverlaySplitView` collapse gives it nearly free) |
| tree-95 | Trash button and count | In the toolbar; number only when > 0; tooltip and name "Trash is empty", "Trash: 1 object", "Trash: 137 objects" | trash-view: The toolbar shows the trash and its count | TrashIndicator.svelte, vault-history.ts | vault/vault-git-vault-history | 1 | port |
| tree-96 | Trash refresh | On vault change, 300 ms after the lists or the git head change, and on window focus; overlapping refreshes are folded into one more run; an error keeps the old entries | trash-view | TrashIndicator.svelte, trash.svelte.ts | vault/vault-git-vault-history | 1 | port |
| tree-97 | Trash view | Replaces the main area. The button toggles it; "Close" closes; opening any object closes it; it and the vault history replace each other | trash-view: The trash view lists deleted objects | TrashView.svelte | vault/vault-git-vault-history | 2 | port |
| tree-98 | Trash rows | Newest first: type icon and label, title or "(untitled)", "deleted <when>": just now, N min ago, N h ago, yesterday, N days ago, then YYYY-MM-DD. Empty: "The trash is empty." | trash-view: The trash view lists deleted objects | TrashView.svelte, vault-info.ts `whenText` | vault/vault-git-vault-history | 1 | port |
| tree-99 | Restore | "Restore", then "Restoring…". The object returns with its path and is in the tree; the trash view stays open. Only the newest copy of an object offers it; others read "older copy" with tooltip "Restore brings back the newest copy of an object" | trash-view: Restore puts an object back | TrashView.svelte | vault/vault-git-vault-history | 2 | port |
| tree-100 | Restore refused | A live object with that uuid: "<uuid> already exists in the vault; nothing was restored", shown in the view | object-trash: Restore from trash | core/src/trash.rs | none | 1 | port |
| tree-101 | Empty trash | Button only when not empty; dialog "Empty the trash?", "N objects will be removed from the trash for good. This cannot be undone from Cerbo." and for a git vault " Versions already committed stay in the vault's history."; Cancel changes nothing; "Emptying…" while running; refused while sync waits on conflicts | trash-view: Empty trash removes everything for good; object-trash: Emptying the trash | TrashView.svelte | vault/vault-git-vault-history | 2 | port |
| tree-102 | Agent object opens | A temporary note, database or canvas made by an agent opens in the main area at once, after unsaved edits of the open page are saved | temporary-objects: Opens in the main area | stores.svelte.ts | vault/agent-temporary-objects | 2 | port |
| tree-103 | Temporary look | Another background of the main area in both themes, and a bar "Temporary note" (or database, canvas), "It is not in your vault and is deleted when Cerbo closes.", buttons "Save to Vault" ("Saving…") and "Discard" | temporary-objects: Marked as temporary | TemporaryBar.svelte | vault/agent-temporary-objects | 2 | port |
| tree-104 | Temporary section | "Temporary" above the tree, oldest first, at most 40% of the height then scrolls; gone when empty. Never in the tree, search or link completion | temporary-objects: Temporary section in the sidebar | TemporarySection.svelte, temporary.ts | vault/agent-temporary-objects | 2 | port |
| tree-105 | Temporary row menu | "Open", "Save to Vault", "Discard"; button named "Actions for <title>" | temporary-objects: Temporary section in the sidebar | TemporarySection.svelte | none | 1 | port |
| tree-106 | Save to Vault | Same uuid, now a vault object in the tree; bar and row vanish; it stays open. Error: "Could not save to the vault: …" | temporary-objects: Save to Vault | stores.svelte.ts | vault/agent-temporary-objects | 2 | port |
| tree-107 | Discard | Dialog "Discard temporary object?", “<title>” is deleted at once. It was never in your vault, so it cannot be restored. Then the previous history step that still opens is shown, else the first page. Error: "Could not discard: …" | temporary-objects: Discard | stores.svelte.ts | vault/agent-temporary-objects | 2 | port |
| tree-108 | Live changes | An agent edit re-reads the open temporary page unless it has unsaved edits; a saved or removed one updates the lists | temporary-objects: Tools work by UUID | stores.svelte.ts | none | 2 | port |
| tree-109 | Edit a temporary object | Editor and viewers read and write it like a vault object; no attachments, no last page, no reveal | temporary-objects: Not part of the vault | src-tauri/src/temporary.rs | none | 2 | port |
| tree-110 | Quit list | The quit prompt lists unsaved objects of all vaults (another vault's name is shown): "One temporary object was not saved and will be deleted:" or "N temporary objects were not saved and will be deleted:". Per row "Save to Vault", then "Saved" with the prompt staying open; an error is shown on the row. Tab order: rows, Cancel, Quit | application-lifecycle: Quit lists unsaved temporary objects | ExitConfirmation.svelte, TemporaryQuitList.svelte | vault/agent-temporary-objects | 2 | port |
| tree-111 | Gone after closing | All temporary objects are deleted at exit and again at start (after a crash) | temporary-objects: Gone when Cerbo closes | src-tauri/src/temporary.rs, lib.rs | vault/agent-temporary-objects | 1 | port |
| tree-112 | A window counts | The daemon counts connections made as `ClientKind::App` that sent `Call::Subscribe` as windows, and refuses to make a temporary object when there is none. The relm4 app must connect and subscribe that way | temporary-objects: A window is needed | src-tauri/src/agent.rs, cerboid/src/server.rs | vault/agent-temporary-objects (needs it) | 2 | port |

### 1.10 Where spec and code differ

1. Specs say "New page here" and "New Page dialog"; the code says "New note here" and creates at once without a dialog. The Add menu has five kinds, not two (`object-creation` is the newer spec).
2. `desktop-tree-editing` gives "(N pages)" in the folder-not-empty error; core says "(N objects)".
3. `object-trash`, "Read-only objects cannot be deleted" is stale: `object_delete` refuses only a missing object, an unreadable `meta.ttl` and the default view.
4. The delete dialog says "permanently delete" and "Delete note?" for every type, though the object goes to the trash.
5. The Move dialog is titled "Move Page" for every type.
6. The spec says opening a page by any means expands its folders. The code does so only for objects in `page_list`, not for viewer objects or memories, and never in an own view.
7. `vault-tree-view` says the layout hides no page. That is about the layout file: the type filter can still hide notes.
8. A note made in an own view joins it; a database or canvas does not.
9. Spec order of the row menu puts Copy link after Add to chat context; in the code it follows Rename.
10. After deleting the open object the first page of the list opens, not "Index".
11. The Rename Folder hint says "Every page", yet all object types move.

## 2. Backend

The Tauri commands are thin: they build a `CerboContext`, call `cerbo_core` on a
blocking thread and return the error as a string. The relm4 app can call the
core functions directly. Argument names below are the JSON ones.

### 2.1 Types (all in core)

```rust
// core/src/object.rs
pub struct ObjectEntry { uuid, title: String, object_type: ObjectType,
    virtual_path: Option<String>, has_page: bool, file: Option<String> }
pub enum ObjectType { Note, Attachment, Ontology, View, Database, Memory, Canvas }
// ObjectType::ALL is the display order; ObjectType::table() gives label, plural, diffable
// core/src/tree.rs
pub struct TreeLayout { pub pinned: Vec<String>, pub order: BTreeMap<String, Vec<String>> }
// core/src/view.rs
pub struct ViewMeta { uuid, title: String, default: bool }
pub enum ViewNode { Folder { name, children }, Object { uuid } /* alias "page" */, Query { name, sparql } }
pub enum ResolvedNode { Folder { name, children }, Page { uuid, title, missing },
    Object { uuid, title, object_type }, Query { name, children, total: usize, error: Option<String> } }
pub type QueryRunner<'a> = &'a dyn Fn(&str) -> Result<Vec<String>, String>;
pub const QUERY_ROW_CAP: usize = 137;
```

### 2.2 Commands

| command (args) | behind it | notes |
|---|---|---|
| `page_list()` | `cerbo_core::page::page_list` | no memories |
| `object_list()` | `object::object_list` | sorted by title; the UI drops views itself. `object::tree_objects(ctx)` is the same list without views: use it |
| `object_types()` | `ObjectType::table()` | src-tauri/src/info.rs:114 |
| `page_create(title, slug, virtualPath)` | `page::page_create_with_metadata` | returns the uuid |
| `page_read(uuid)`, `page_write(uuid, content)` | `page::*` | context chosen by `temporary::ctx_for` |
| `page_update_title(uuid, newTitle)` | `page::page_update_title` | changes `meta.ttl`, and the H1 only when it is the first line; the open page must be re-read |
| `page_move(uuid, virtualPath?)` | `page::page_update_virtual_path` | used for every type; `object_move` is the same plus a refusal for views, and the front end does not call it |
| `page_delete(uuid)` | `object::object_delete` | to `trash/<stamp>-<uuid>[-n]` |
| `object_create(objectType, title, virtualPath?)` | `object::object_create_typed(ctx, type, title, path, &run)` | under `IndexGate`, needs a query runner |
| `object_rename(uuid, title)` | `object::object_rename` | temporary-aware; empty title: "the title must not be empty"; attachments keep the file |
| `folder_rename(oldPrefix, newPrefix)` | `page::folder_rename` | `FolderRenameReport { changed: Vec<String>, failed: Vec<(String, String)> }` |
| `tree_layout()` | `tree::tree_layout` | from the default view's `view.toml` |
| `folder_create(path)`, `folder_delete(path)` | `tree::*` | pin, unpin |
| `folder_set_order(parent, entries)` | `tree::folder_set_order` | returns the normalised list; root is `""` |
| `view_list()` | `view::view_list` | default first, then by title |
| `view_get(uuid)` | `view::view_get(ctx, uuid, run)` | runs the queries |
| `view_nodes(uuid)` | `view::view_nodes` | stored nodes, for edits |
| `view_update(uuid, title?, nodes)` | `view::view_update` | whole tree; validates queries |
| `view_create(title, nodes)` | `view::view_create` | front end uses `object_create`; one e2e spec calls it |
| `view_delete(uuid)` | `view::view_delete` | errors: "the default view cannot be deleted" / "has no nodes" / "cannot be renamed" |
| `trash_list()` | `trash::list` | JSON `{uuid, kind, title, deleted, entry}`, newest first |
| `trash_restore(uuid)` | `trash::restore` | newest entry |
| `trash_empty(vaultId)` | daemon `Call::TrashEmpty { vault }` | src-tauri/src/info.rs:153; `{removed: n}`; person's client only |
| `temporary_list(vaultId)` | daemon `Call::TemporaryList { vault }` | oldest first |
| `temporary_save(vaultId, uuid)` | daemon `Call::TemporarySave { vault, object }` | on the vault's write queue |
| `temporary_discard(vaultId, uuid)` | daemon `Call::TemporaryDiscard { vault, object }` | |
| `temporary_gone(uuid)` | `temporary::was_temporary(cache_dir, uuid)` | |
| `ui_settings_load`, `ui_settings_save` | `ui_settings::{load_ui_settings, merge_ui_settings}` | sidebar width and visibility |
| `ui_settings_set_collapsed_folders(vaultId, paths)` | `ui_settings::set_collapsed_folders` | |
| `ui_settings_set_active_view(vaultId, viewId?)` | `ui_settings::set_active_view` | null removes the entry |
| `ui_tree_filter_get(vaultId)`, `ui_tree_filter_set(vaultId, types)` | `ui_settings::{tree_hidden_types, set_tree_hidden_types}` | hidden types, not shown ones |
| `vault_open`, `vault_set_active`, `vault_update_last_page(vaultId, uuid)`, `state_load` | core vault and state | see 2.4 |
| `vault_objects_list(vaultId)` | `vault::list_vault_objects` | link pickers |
| `attachment_open(uuid)`, `attachment_list(uuid)`, `prefix_map_get()`, `link_take()` | core | touched by opening |
| `app_exit` | src-tauri/src/lib.rs | clears temporary objects, keeps the window size |

### 2.3 Events

| event | payload | reaction |
|---|---|---|
| `vault-objects-changed` | `{vaultId}` | reload lists, layout, views, prefix map, if it is the open vault |
| `page-file-changed` | `{vaultId, uuid}` | the open page changed on disk (editor area) |
| `agent-event` | daemon events; here `{kind: "temporary_changed", vault, object, change: created, changed, saved or removed}` (`Event::TemporaryChanged`) | handled one at a time in arrival order. created: reload the list, save pending edits, open. changed: reload the list, re-read the open page unless dirty. saved: reload all. removed: reload the list, leave the object |
| `guide-warning` | list of messages | toast |
| `git-event` | git status | updates the git state; the trash count is refreshed when its `head` changes |
| `agent-connection` | daemon link state | only the agent area listens. The temporary list is **not** re-read after a reconnect today; doing so in the port would be an improvement |
| `semantic-index-ready` | | only the links and similar notes panels listen. An active view with query nodes is **not** re-run, so a query that failed before the index was built keeps its error until the next reload |

### 2.4 Logic only in `src-tauri`

- `src-tauri/src/lib.rs:47-113` `get_context`, `get_vault_ctx`, `off_main_reporting`: contexts, and running a job on a blocking thread while collecting guide warnings. About 65 lines.
- `src-tauri/src/lib.rs:483-542` `vault_open`: require the vault, refresh the guide, `layout_migration::move_flat_tree_file`, ontology storage migration, finish an interrupted import, start the watcher. The order matters. About 60 lines.
- `src-tauri/src/index.rs` (703 lines): file watcher and index worker. `objects_change_worker` (about 415-441) waits for 200 ms of quiet, takes a snapshot of each touched object (has_page, type, title, virtual path, slug, mime) and emits `vault-objects-changed` only if the snapshot differs from the known one; lost watcher events cause a full rescan. That comparison is why saving text does not reload lists. `page_change_worker` (about 446-470) emits `page-file-changed`. The index worker has a 300 ms debounce, a 2 s retry, and embeds every 10 minutes.
- `src-tauri/src/view.rs:30-60` the query runner: `semantic::query` under the `IndexGate`, then `view::pages_from_output`.
- `src-tauri/src/temporary.rs:18-33` `ctx_for`: if `cerbo_core::temporary::holds(temp, uuid)` use the temporary context `<cache>/temporary/<vault-id>/`, else the vault. The vault id is the identity id, not the registry id. 86 lines in all.
- `src-tauri/src/agent.rs:140-265` `DaemonLink`: connection pool, event thread, reconnect with backoff, replacing a stale daemon. The file has 1059 lines, shared with the agent area.

Recommendation: move these into a UI-free library module of the new crate (or a shared crate if `src-tauri` should use it too), and replace `emit` with a channel.

### 2.5 Logic only in TypeScript

Core has `tree::{build_tree, compare_names, folder_tree}` and
`vault::validate_virtual_path`. `core::tree::TreeNode` does **not** serve the UI: it
has no type filter, no object count, and a `Page` node does not tell a Memory
from a Note. Port the following as plain Rust modules without GTK, and port
their unit tests (`*.test.ts` beside each) with them.

| TypeScript | lines | what to port |
|---|---|---|
| `page-tree.ts` | 497 | the tree model below |
| `view-tree.ts` | 302 | view rows and edits below |
| `tree-drag.ts` | 59 | threshold, zones, drop placement |
| `virtual-path.ts` | 57 | validation texts, `suggestionKey` |
| `temporary.ts` | 115 | texts, merging temporary objects into lookups and out of search |
| `vault-history.ts` (trash part) | about 50 | `trashCountText`, `deletedTime`, `restorable`, `emptyTrashText` |
| `cerbo-open.ts` | 41 | the open rule |
| `nav-history.ts` | 31 | steps and index |
| `write-queue.ts` | 15 | serial queue; a failed job does not stop later ones; the reload is part of the job |
| `trash.svelte.ts` | 54 | folded refresh |
| `stores.svelte.ts` | 2405 (shared) | orchestration in 2.6 |

**Tree model** (`page-tree.ts`)

```ts
buildPageTree(pages, layout, hidden): TreeNode[]
flattenVisible(tree, collapsed): TreeRow[]
placement(tree, item, parent, index): { move, parent, order } | null
moveBy(tree, row, delta): Placement | null
treeKeyAction(rows, index, key): focus | collapse | expand | toggle | open | null
```

- `buildPageTree`: count all objects per ancestor folder (`objectCount`). Create nodes for pinned folders with ancestors. For each object whose type is not hidden, create its folders, add one to `pageCount` on each, and append the row. Sort each level (folders first, `compare_names`, then uuid), then pull the entries of `order[parent]` to the front in list order. Recurse.
- `flattenVisible`: depth-first; a collapsed folder gives its own row only. A row holds kind, depth, expanded, hasChildren and counts. Stable row keys: `f:<path>`, `p:<uuid>`, in views `v:<path>`.
- `placement`: null if a folder would go into itself or a descendant, or the parent is unknown. `keys` = the parent's children keys; clamp the index; if the item's key is already there remove it and lower the index by one if it was before it; insert. Same parent and same index: null. `move` is set only when the parent changes: object to `parent` (null for root), or folder to `parent/name`. `order` is the full new key list.
- `moveBy`: with delta +1 the insertion index is `i + 2` (before removal), with -1 it is `i - 1`; null at the ends.
- `treeKeyAction`: next/prev wrap, and with no focused row give the first/last; the rest is in table 1.3. The parent row is the nearest folder above with depth - 1.
- `revealPath` drops the ancestors of a path from the collapsed set. `carryCollapsed(from, to)` rewrites `from` and `from/...`. `pruneCollapsed` keeps existing folders only.

**Drag** (`tree-drag.ts`): threshold `hypot(dx, dy) > 4`. Zones in 1.6. `dropPlacement` maps before/after to the target's parent and index (+1 for after), `inside-first` to 0, `inside-last` to the child count. `rootPlacement` = last at the root.

**Views** (`view-tree.ts`)

- `buildViewTree`: folder paths are made up from indexes (`~0`, `~0/1`, below a query `~2/q0`), so they never equal a vault path. `nodePath` holds the indexes of the stored node and is null for query results. A missing page is titled "Missing page". Query info as in 1.8.
- Edits work on `view_nodes` output and send the whole list to `view_update` with `title: null`: `removeAt`, `moveAt` (swap with the neighbour), `appendObject`, `dropViewNode(nodes, from, target, zone)`, `dropViewNodeAtRoot`.
- `dropViewNode`: refuse the node on itself, a folder into its own subtree, or "inside" on a non-folder. Remove the source first; if the source stood earlier at a level shared with the target path, lower that index of the target path by one. Then insert. Null if parent and index equal the original.
- The default view's own uuid is treated as "no view" (`viewIdToShow`); it is never offered in "Add to view".

### 2.6 Orchestration to keep (`stores.svelte.ts`)

- All vault mutations go through one serial queue, together with the reload after them, so quick repeated Alt+Down presses apply in order.
- Reload order: `temporary_list`, `page_list`, `object_list` without views, `tree_layout`, then the active view.
- `placeRow(p)`: the move (`page_move` or `folder_rename`, carrying the collapsed state), then `folder_set_order(p.parent, p.order)`, one reload, then reveal `p.parent`.
- `openVault`: leave hooks of the editor (save pending edits); migration, not-fetched and folder-name checks; `vault_open`; `vault_set_active`; filter; pages; prune collapsed; active view; objects; prefix map; open the restored page.
- `openPage`: push history, close a diff, history or trash view, read, reveal, `vault_update_last_page`, attachments. For temporary pages the last three are skipped.
- Restoring from the trash refreshes the open object if it is the restored one, without closing the trash view.
- Quit: leave hooks, save UI settings, exit commit of a git vault (other area), then `app_exit`, which clears temporary objects.

## 3. Strings and handles e2e tests rely on

The suite reads the DOM. In GTK, keep these identifiers as widget names (or
accessible ids) so ported tests map one to one.

- **Row data**: kind (folder/page), key, path, uuid, object type (`data-kind`, `data-key`, `data-path`, `data-uuid`, `data-object-type`); states `active`, `drop-before`, `drop-after`, `drop-inside`; `drag-ghost`; `root-drop`.
- **Test ids**: `view-switcher-select`, `view-switcher-select-option` (`data-value` = view uuid), `tree-filter`, `view-menu`, `view-error`, `toolbar-new`, `toolbar-more`, `toolbar-close`, `toolbar-left-panel`, `rename-view-dialog/-input/-confirm`, `rename-object-dialog/-input/-confirm`, `trash-button` (`data-count`), `trash-count`, `trash-view`, `trash-close`, `trash-empty`, `trash-empty-state`, `trash-empty-confirm`, `trash-empty-text`, `trash-empty-cancel`, `trash-empty-yes`, `trash-entry` (`data-uuid`), `trash-restore`, `trash-scroll`, `object-row-title`, `temporary-section`, `temporary-row`, `temporary-row-menu`, `temporary-bar`, `temporary-save`, `temporary-discard`, `temporary-discard-confirm`, `temporary-discard-cancel`, `quit-temporary`, `quit-temporary-note`, `quit-temporary-row` (`data-uuid`, `data-saved`), `quit-temporary-save`, `quit-cancel`, `quit-confirm`, `image-viewer`, `database-viewer`.
- **Dialog ids**: `#move-path`, `#new-folder-path`, `#rename-folder`, `#rename-title`; `.confirm-modal`, `.dialog-modal .primary-btn`, `.error-msg`.
- **Menu action ids**: `new:page`, `new:view`, `new:database`, `new:canvas`, `new:folder`, `filter:<Type>` with a checked state, `row.open`, `row.add-to-chat`, `row.move`, `row.rename`, `row.copy-link`, `row.delete`, `view.rename`, `view.delete`, `folder.new`, `page.delete`, `object.new.view`, `nav.back`, `nav.forward`.
- **Labels matched as text**: "All notes", "Untitled", "Untitled view", "Rename folder", "Delete folder", "New folder", "Move down", "Move to…", "Delete", "View menu: <title>", ", Image", ", Agent memory", "Agent memory" (type in search), "folder already exists: archive", "moved to the trash", "1 object", "vault's history", "Temporary note", "Temporary database", "2 temporary objects", "One temporary object".
- **Window title** is `<object title> — …`; tests read the part before " — ".

## 4. E2e scenarios to carry over

Phone variants are left out unless noted.

`vault/page-tree`
- a page moved to `notes/rust` nests under two folder rows and is active
- a click on the folder row collapses and expands it
- h collapses, l expands, l again steps into the folder
- Rename folder from the context menu, name prefilled, page follows
- Move to… with an empty path puts the page at the root and the folder vanishes

`vault/tree-editing`
- start order: folder first, then titles
- j and ArrowDown move focus in preview
- Alt+ArrowUp moves the row and keeps focus on it
- drag a page before another row
- drag a page into a folder, right after a row there
- New folder from the empty space menu
- drag a folder into a folder with its pages
- no indicator over the folder's own subtree; Escape cancels the drag
- Move down from the row menu
- Delete folder only for an empty folder
- New Folder refuses an existing folder and shows the error

`vault/leftover-tree-toml`
- the pinned folder from an old `tree.toml` shows
- the file is gone and its content is in the default `view.toml`

`vault/sidebar-edge-reveal`
- the left edge reveals a full-size tree without page reflow; leaving hides it
- a sidebar shown with Ctrl+\ stays

`vault/object-tree`
- ontology shown, attachments and memory hidden by default, filter button marked
- views are not rows
- the filter lists present types with states; attachments stay shown after a restart
- the type is announced for an object row
- an image row opens the image viewer and is active
- move an ontology into a new folder
- rename an attachment, its file stays
- show memories, open one as a page, hide them again
- hiding attachments hides the folder holding only them

`vault/object-tree-memory-links`
- a cerbo link and a wikilink open a memory
- a memory backlink has the memory icon and opens
- search marks a memory and opens it

`vault/object-creation`
- the New menu lists the five kinds in order
- the empty space menu lists the same
- a folder menu makes a note in that folder and offers no view
- New folder asks for a name; Escape makes nothing
- New view is made, shown, and named at once
- "New view" from the command palette
- rename and delete a view from the view menu; back on All notes
- Ctrl+N makes a note and opens no menu or dialog

`vault/page-navigation`
- Alt+Left / Alt+Right through opened pages; nothing at the end
- opening another page drops forward steps
- Go back / Go forward are offered only when they apply
- Shift+J / Shift+K in sidebar order, wrapping
- Shift+J types a letter in the editor

`vault/outside-objects`
- a page made outside is listed and links to it resolve
- a rename outside shows
- a removal outside drops the row and breaks links
- saving a page does not reload the lists (count list calls through a test hook)

`vault/views-in-backlinks`
- a view listing the page is among its backlinks; a click shows the view and keeps the page

`vault/vault-git-vault-history` (trash part)
- a discarded new object is in the trash with count 1; Restore brings it back to the tree
- Empty trash asks; Cancel keeps the entries; yes removes them
- an object trashed on disk is counted and comes back when its change is discarded

`vault/agent-temporary-objects`
- what the agent made opens, with bar and another background, stored in the cache only
- it is in the Temporary section, not in the tree
- its row reopens it
- Save to Vault keeps the uuid and moves it into the tree
- Discard asks, deletes, and shows what was open before
- the quit prompt lists unsaved objects; Cancel keeps them
- Tab reaches every button of the prompt; Escape dismisses it
- save one from the prompt, quit: only the saved one is left

Parts of other files
- `editor/page-crud-editor`: create with Ctrl+N and name by typing; delete from the ⋯ menu
- `vault/window-toolbar`: rename from the ⋯ menu; both panel toggles
- `vault/command-palette`: `>folder` + Enter opens New Folder with focus
- `vault/canvas-viewer`: New canvas opens with the title ready; back and forward between page and canvas
- `vault/attachment-viewers`: Shift+J steps onto attachments
- `vault/vault-open`: the seeded vault opens and lists its pages

New scenarios worth adding, not covered today: collapsed state after a restart;
opening a page reveals it; reorder, drag and remove inside an own view; query node
cap and error; missing row; path suggestions by keyboard; Delete folder blocked by
hidden objects; restore refused; active view remembered; clipboard after Copy link.

## 5. Hard parts in GTK4

These are recommendations from reading the code; none has been prototyped.

1. **Tree widget.** Use a flat `gio::ListStore` of visible rows in a `gtk::ListView`, filled by the ported `flatten_visible`, not `gtk::TreeListModel`. One pure model then serves both the default tree and own views, and is unit tested without GTK. Diff old and new rows by key and splice only the changed range, so that focus and scroll survive a reload. After Alt+Up restore focus by row key. ListView recycles widgets: rows off screen do not exist, so tests must read the model or scroll first.
2. **Active row and focus are separate.** Moving focus must not open or select. Use `gtk::NoSelection` and a CSS class for the active row, and set the accessible selected, expanded and level states by hand, since these otherwise come from the selection model and `TreeExpander`.
3. **Keys.** ListView binds arrows, Tab, Space and Enter itself. Put an `EventControllerKey` in the capture phase on the list and pass the key to `tree_key_action`; always stop recognised keys. For non-Latin layouts translate the hardware keycode with the first Latin layout group.
4. **Drag with four zones.** GTK drag-and-drop (`DragSource`, `DropTarget`) starts a compositor drag that is hard to synthesize in tests. Use `gtk::GestureDrag` on the list, as the current code does with raw pointer events: find the row under the pointer, compute the zone, draw the line in an overlay, claim the sequence past 4 px so no click follows. Escape and loss of window focus cancel. Add slow auto-scroll at the list edges, which the current app lacks, only if wanted.
5. **Menus.** `gtk::PopoverMenu` lacks j/k and a check menu that stays open. Build one small popover component (list of label, hint, enabled, checked, destructive, action id) and use it for row, New, filter, view and temporary menus. Popovers are clamped to the window by GTK.
6. **Path field.** `gtk::Entry` with a non-autohide `gtk::Popover` holding at most 8 rows, driven by the ported `suggestion_key`. `EntryCompletion` is deprecated and its Tab and Enter behave differently.
7. **Edge peek.** Put the content in a `gtk::Overlay` with the sidebar in a `gtk::Revealer` (slide right, 150 ms) and a motion controller on the window for x <= 8. `adw::OverlaySplitView` in collapsed mode also overlays, but dims the content and closes on click, so it fits the narrow layout better than the peek. Avoid two instances of the tree: move the one tree widget between parents.
8. **Ordering of background work.** Run core calls on a blocking thread, and all writes through one worker with a queue (a relm4 `Worker`), each job including its reload. Tag results with the vault id and drop those of a vault no longer open. Deliver watcher and daemon events through one channel to the main loop and handle temporary events in sequence.
9. **Watcher and index.** The snapshot comparison and debounce in `src-tauri/src/index.rs` need a UI-free home with a callback. Without it either each autosave rebuilds the tree or outside changes are missed.
10. **Theme-dependent temporary look.** A CSS class on the main area with a background mixed from Adwaita named colours, so both themes work; the test compares it to the normal background, which needs a widget-level check or a screenshot in GTK.
11. **Test access.** Rows need stable names carrying key, uuid, path and type. If the driver is AT-SPI, only name, role, state and accessible attributes are visible, so a small debug interface that prints the row model as JSON is likely cheaper and faster than walking the accessibility tree.

## 6. Open questions

1. Keep the texts "permanently delete", "Delete note?" and "Move Page" for all types, or correct them in the port?
2. Should opening a viewer object or a memory reveal its row, as the spec reads, or stay as today?
3. Should a database or canvas made in an own view join it, as a note does?
4. Is the narrow (phone-sized) window in scope for the native desktop? The two rows marked phone layout depend on it, as does the project rule on phone tests.
5. Which e2e driver is used? It decides how the handles of section 3 are exposed.
6. Should the logic of 2.4 be shared with `src-tauri`, or copied into the new crate?
