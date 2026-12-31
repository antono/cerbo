# Parity: viewers

Viewers of objects that are not pages: database, canvas, ontology, image, PDF
and other attachments, and the choice of a viewer.

Specs: `object-viewers`, `database-editing`, `database-object`,
`database-semantics`, `ontology-viewer`, `ontology-management`,
`agent-database-tools`. Active changes: `add-canvas-object`,
`fix-canvas-pinch-zoom`, `compact-comment-dialog`. Added as a neighbour:
`visual-zoom` (the image viewer opens it; the page preview and the agent panel
use the same viewer).

Scope words: **UI** = cerbruno must implement it; **SHARED** = core or the
daemon does it, cerbruno must only not break it; **OUT** = not for cerbruno,
with the reason. Paths are relative to the repository. "V/" stands for
`src/lib/viewers/`. "e2e/" stands for `e2e/specs/vault/`.
Facts come from reading the code; no test was run for this document.

State of cerbruno today: a non-page object shows only the notice
"«kind»: cerbruno cannot show this yet."; the worker
(`cerbruno/src/worker.rs`) knows only read, save and overwrite of a page.

## Counts

| Scope | Entries |
|---|---|
| UI | 44 |
| SHARED | 30 |
| OUT | 21 |

## 1. Opening an object, the shared header, the right panel

### viewers-01 · object-viewers · Opening through a viewer — UI
- **Sees and does**
  - A click on a tree row, a `cerbo:` link, a search hit or a backlink opens the object. Page and Memory: page editor. Object with a viewer: the viewer replaces the editor. Other attachment: the system's default application. View: becomes the sidebar's active view.
  - Unknown uuid: error "Nothing in this vault has the id {uuid}."; a deleted temporary object has its own text. A link that names another registered vault opens that vault first; an unregistered one gives an error beginning "The link points to a vault that is not registered here".
  - Opening pushes the navigation history (back and forward cross pages and viewers) and closes an open diff, history or trash view.
  - While loading: "Loading…". Failure: "The {label} viewer failed to load: {why}".
  - Header above every viewer: type icon and title. A click on the title (tooltip "Rename") edits it in place; Enter or leaving the field saves, Escape cancels, an empty or equal title changes nothing. A new object opens with its title in editing. An attachment that has a file also gets the button "Open in the default application".
  - An attachment without bytes says "{title} is not downloaded: its bytes are still on the LFS server; the next sync downloads it." or "{title} has no file."
- **Backend**: `object_list` core/src/object.rs:822; `list_vault_objects` core/src/vault.rs:111 (gives `file` and `not_downloaded`); `object_rename` core/src/object.rs:907. To port: the decision in src/lib/cerbo-open.ts:28, `openCerboObject` src/lib/stores.svelte.ts:1518, `openCerboObjectIn` :1554, the header V/ViewerHeader.svelte:47-90, `missingFileText` V/registry.ts:86.
- **Tests**: e2e/database-viewer.e2e.ts "opens a database from a cerbo: link and shows its first table", "opens the page of a page cell, which brings the editor back", "finds a database in search and opens it in its viewer"; e2e/canvas-viewer.e2e.ts "steps back to a page and forward to the canvas"; e2e/object-tree.e2e.ts "opens the image in its viewer from its row", "renames the attachment and keeps its file"; e2e/vault-git-lfs-offline.e2e.ts (not downloaded).

### viewers-02 · object-viewers · Choosing a viewer — UI
- **Sees and does**: Database, Canvas and Ontology by object type. Attachments by the lower-case extension of the stored file, else of the title: `pdf`; `png jpg jpeg gif webp avif svg bmp ico`. A name that is only a dot-file has no extension. No match: the default application.
- **Backend**: none in core. Port V/registry.ts:52-83. Highest priority wins, the first wins a tie. No built-in viewer sets a priority today, so a plain `match` gives the same result.
- **Tests**: V/registry.test.ts; e2e/attachment-viewers.e2e.ts.

### viewers-03 · object-viewers · Right panel per object kind — UI
- **Sees and does**: Database, canvas, ontology and attachments have the tabs Links, Agent and History; a page has all tabs. If the remembered tab is not among them, Agent shows and the remembered tab comes back on the next object that has it. Similar notes show only for a page. The agent's context chip names the open object.
- **Backend**: port `panelSubjectOf` src/lib/panel-subject.ts:34 and `shownTab` src/lib/right-panels.ts:130. The panels themselves belong to other areas; this area only gives them the open object (uuid, kind, title, tabs).
- **Tests**: e2e/database-viewer.e2e.ts "shows the right panel with the database's tabs"; e2e/ontology-viewer.e2e.ts "shows the right panel with an ontology's tabs"; src/lib/panel-subject.test.ts, src/lib/right-panels.test.ts.

### viewers-04 · object-viewers · Viewer plugin contract — OUT (webview build)
- Folders found by `import.meta.glob` and lazy loading are a feature of the web bundle. In Rust an enum of viewers with one module each is enough; keep one place that maps an object to its viewer.
- **Tests**: V/registry.test.ts.

### viewers-05 · object-creation (change add-canvas-object) · Object kinds — UI (shared with the sidebar area)
- **Sees and does**: every New or Add menu lists Note, View, Database, Canvas, Folder in this order. New in a folder's row menu creates the object in that folder; a View is not offered there. Ontology is a kind (icon, tabs) that cannot be created from a menu.
- **Backend**: `object_create_typed` core/src/object.rs:936 (needs a SPARQL runner for views). Order and icons: src/lib/object-kinds/*/kind.ts.
- **Tests**: e2e/object-creation.e2e.ts "lists Page, View, Database, Canvas and Folder in the toolbar New menu", "lists the same kinds in the Add menu of empty sidebar space", "makes a page inside a folder from its row menu, and offers no view there".
- **Note**: the test title says "Page"; the spec takes the label "Note" from the type table.

## 2. Database

One file set (`schema.toml`, `tables/*.csv`), read whole and edited by one
operation at a time. The old app calls core directly, not the daemon:
`database_read` core/src/database.rs:265 and `database_edit`
core/src/database_edit.rs:139 (`DatabaseEdit` :34, `EditResult` :126). The
daemon has the same operations (`Call::DatabaseRead` core/src/rpc/mod.rs:1065,
`Call::DatabaseEdit` :1213). Every edit returns the whole new database: show it.

### Layout of the screen (from code; the specs do not describe it)
- A row of tabs, one per table: name, row count and, when set, a badge with the class (tooltip "Each row is a {class}"). Last: "Add table". The selected tab has the menu "Table {name} actions": Rename table, Set class, Delete table. No tables: "This database has no tables."
- The grid: a column of row menus ("Row N actions": Edit row, Delete row), one column per database column, last "Add column". The header is sticky and shows name and type label ("→ {table}" for a ref, "(several)" when multiple). Its menu "Column {name} actions": Rename column, Edit column, Delete column. Under the grid: "Add row". Empty: "No rows." or "This table has no columns."
- Above the grid: the error of the last action (an alert), then the database's warnings.
- Column types, in this order: Text, Number, Yes / no, Date, Date and time, Duration, URL, Email, Choice, Row of a table, Page, File (V/database/types.ts:11-41).

### viewers-06 · database-editing · Editing in the grid — UI
- **Sees and does**
  - Click selects; double click, Enter, F2 or typing starts editing (typing replaces the value with the typed character). Arrows, Home, End, Tab and Shift+Tab move. Enter saves and stays; Tab and Shift+Tab save and move, also across rows; leaving the field saves; Escape cancels. A click on another cell while editing only saves.
  - Yes / no: a click, Space, Enter or F2 toggles at once.
  - Typing on a Choice, Row, Page, File or date-time cell opens its editor without the typed character. In a date-time field Tab walks its parts.
  - Numbers are right-aligned. Yes shows a check mark. Placeholders: "YYYY-MM-DD", "h:mm or PT2H30M".
- **Backend**: `UpdateRow` with only the changed cell. To port: V/database/grid.ts:29-121 and V/database/DatabaseViewer.svelte:173-292.
- **Tests**: e2e/database-viewer-editing.e2e.ts "saves an edited cell to the table file", "moves with the keyboard and starts editing by typing"; V/database/grid.test.ts.

### viewers-07 · database-editing · Strict cell edits — UI
- **Sees and does**: a value that does not fit stays in the field, marked, with "{column}: expected {what}"; nothing is written. `what` comes from `expected_value` core/src/database.rs:564.
- **Backend**: `Column::fits` core/src/database.rs:148 for the form; `check_value` core/src/database_edit.rs:653 (private) also checks that the row, page or attachment exists. Use these instead of the TypeScript copy in V/database/types.ts:80-157, 280. The core message quotes the column name, the TypeScript one does not.
- **Tests**: e2e/database-viewer-editing.e2e.ts "refuses a value that does not fit the column type and saves nothing"; core/tests/fixtures/database-values.json (shared by core and TypeScript).

### viewers-08 · database-editing · Rows — UI
- **Sees and does**
  - "Add row" appends an empty row and edits its first cell.
  - "Delete row" asks "Delete row?" with "“{label}” is removed from table {t}."; the label is the first non-empty value, else "this row".
  - If the row has gone (message contains "no longer exists"), editing ends and the grid reloads with the message shown.
- **Backend**: `AddRow` (returns `row_id`), `UpdateRow`, `DeleteRow` core/src/database_edit.rs:297, :314, :346.
- **Tests**: e2e/database-viewer-editing.e2e.ts "adds a row, edits it at once, and deletes it after asking". The case "row deleted elsewhere" has only a core unit test.

### viewers-09 · database-editing · Ref and page cells — UI
- **Sees and does**
  - A picker with "Search…", an entry "None", a case-insensitive filter by substring, arrows, Enter and Escape.
  - Row of a table: rows of the target table by their first visible column; an empty row reads "(empty row)".
  - Page: pages of the vault, or those of the column's class; also "Create «{typed}» as {class}" when no title equals the text. If the index cannot answer, all pages are listed with a note that says why.
  - File: attachments, plus "Add a file…" (system file dialog).
  - In the grid: row label, page title or file name; a click on a page opens it. A missing target is dim italic with "row not found", "page not found" or "attachment not found". A page of another class is amber with "not a {class}" and can still be saved.
- **Backend**: `pages_of_class` core/src/class_pages.rs:37, `all_pages` :50, `page_create_of_class` :91; daemon `Call::PagesOfClass` core/src/rpc/mod.rs:1075 (cerboid/src/ops.rs:413); `attachment_add` core/src/object.rs:969 with the database's uuid, so the file takes its folder. The rule "do not wait for the index" is src-tauri/src/semantic.rs:403. The class list is retried up to 5 times, 1 s apart, while the index is busy (V/database/class-pages.ts:25). Port V/database/pickers.ts:44-74, V/database/CellPicker.svelte:52-130.
- **Tests**: e2e/database-viewer-editing.e2e.ts "points a ref cell at another row, or at none"; e2e/database-column-semantics.e2e.ts "adds a file to a file cell as a new attachment and shows its name", "picks a page of the column class and creates a new one as that class".

### viewers-10 · database-editing · Columns — UI
- **Sees and does**
  - "Add column" dialog: Name, Type, then by type "Points to table" (first table preselected), "Several values" (Choice, Row, Page, File), "Unit" (Number; placeholder "GiB, EUR…"), the options (Choice). Confirm "Add". "Edit column {name}" has the same without Name; confirm "Save". Rename column is its own small dialog.
  - Checks in the dialog: "name must not be empty", "“id” is reserved for the row ids", "choose the table it points to", "duplicate option “x”", "an option needs a value". A refusal by core shows in the dialog, which stays open.
  - Delete asks "Delete column?" with "Column {c} and its values in every row of {t} are deleted."
- **Backend**: `AddColumn`, `RenameColumn`, `UpdateColumn`, `DeleteColumn` core/src/database_edit.rs:209-296. `AddColumn` takes only name, type and ref, so other settings need a second `UpdateColumn`; if that fails: "The column was added, but its settings were refused: …" (V/database/column-draft.ts:134).
- **Tests**: e2e/database-viewer-editing.e2e.ts "adds a column of each type", "adds, renames, retypes and deletes a column"; V/database/column-draft.test.ts.

### viewers-11 · database-editing · Tables — UI
- **Sees and does**: Add table (core names it "Table", "Table 2", …) and selects it; Rename table; Delete table asks "Delete table?" with "Table {t} and all its rows are deleted." and then selects the first table. Core refuses with: "a table needs a name", "a table name has at most 100 characters", "… cannot name a table: no / or \, no leading dot", "there is already a table …", "table … cannot be deleted: {table.column} points to it".
- **Backend**: `AddTable`, `RenameTable`, `DeleteTable` core/src/database_edit.rs:156-208. Table names compare without case.
- **Tests**: e2e/database-viewer-editing.e2e.ts "adds, renames and deletes a table"; e2e/database-viewer.e2e.ts "switches tables".

### viewers-12 · database-editing · New database — UI
- **Sees and does**: New ▸ Database makes "Untitled database" in the chosen folder, opens it and edits its title. It has the table `Table` with the column `Name`.
- **Backend**: `database_create` core/src/database_edit.rs:362; daemon `Call::DatabaseCreate` core/src/rpc/mod.rs:1200. Flow: src/lib/stores.svelte.ts:2005.
- **Tests**: e2e/database-viewer-editing.e2e.ts "makes a new database from the New menu, its title ready to type".

### viewers-13 · database-editing · Enum cells and options — UI
- **Sees and does**: a Choice cell offers the options in their order, and "None". In the column dialog an option can be added (Enter in the last field or "Add option"), renamed, moved up and down, and removed. Removing a used one is refused: "option … cannot be deleted: 2 cells use it".
- **Backend**: `RenameOption` core/src/database_edit.rs:251, then `UpdateColumn` with the whole list. To port: the renames go one by one, a swap goes through a temporary name (`renameSteps` V/database/column-draft.ts:74), and a failure rolls the renames back (V/database/DatabaseViewer.svelte:451-473).
- **Tests**: e2e/database-column-semantics.e2e.ts "picks a choice in a single choice cell", "renames an option and rewrites the cells that use it", "refuses to delete an option that cells use, naming how many".

### viewers-14 · database-editing · Multiple values — UI
- **Sees and does**: chips in the grid. The editor lists the chosen values with "Move {x} earlier", "Move {x} later" and "Remove {x}", then a picker of the values not chosen yet, and "Done"; Escape drops all changes.
- **Backend**: the cell is one string, one value per line; `Column::values` core/src/database.rs:168. Port `moved` and `joinValues` V/database/pickers.ts:62-74.
- **Tests**: e2e/database-column-semantics.e2e.ts "sets several values of a multiple choice cell".

### viewers-15 · database-editing · URL, email, date-time and duration cells — UI
- **Sees and does**
  - URL and email are links; a click opens the browser or a new message and does not edit.
  - Date and time shows local "YYYY-MM-DD HH:MM" and is edited with a date and time picker. An unchanged value keeps its stored text; a changed one is stored with the local offset only if the old one had an offset.
  - Duration shows words ("2 h 30 min"; units y mo w d h min s). `2:30` is stored as `PT2H30M`, `0:00` as `PT0S`; a lower-case ISO form is upper-cased.
- **Backend**: only validation is in core. Port V/database/cells.ts:16-101 and `linkOf` :147.
- **Tests**: e2e/database-column-semantics.e2e.ts "shows each new type in its cell", "opens a url in the browser"; V/database/cells.test.ts.

### viewers-16 · database-editing · Number units — UI
- **Sees and does**: the unit follows every non-empty number ("24 GiB"). Typing "137 EUR" stores `137`; the unit is matched without case. In editing only the number shows.
- **Backend**: port `stripUnit` and `withUnit` V/database/cells.ts:103-119.
- **Tests**: e2e/database-column-semantics.e2e.ts "stores a number typed with its unit as the number alone".

### viewers-17 · database-editing · Changing a column type — UI
- **Sees and does**: a refused change stays in the dialog with the text of core: "column … keeps its type: 2 cells do not fit a number, such as 137 or -1.5e3, starting with "many"", or "column … stays multiple: the cell of row {id} holds 2 values". Text to Choice without options takes the distinct values.
- **Backend**: `update_column` core/src/database_edit.rs:532.
- **Tests**: e2e/database-column-semantics.e2e.ts "turns a text column into a choice with its distinct values as options", "refuses to turn multiple off while a cell has several values".

### viewers-18 · database-editing · Invalid stored cells — UI
- **Sees and does**: shown as stored with a red tint; tooltip and accessible name end in "(does not fit: expected …)". Editing another cell of the row works.
- **Backend**: core already checks only changed cells (core/src/database_edit.rs:320). Port `cellView` and `cellNote` V/database/types.ts:203-262.
- **Tests**: V/database/types.test.ts; core unit tests. No e2e case names it.

### viewers-19 · database-editing · Ids for a table without them — UI
- **Sees and does**: nothing extra; the first edit just works. A repeated or empty id gives the refusal of core: "table … cannot be edited: repeated id 7".
- **Backend**: rows are addressed by id, so the UI must send `AssignIds` (core/src/database_edit.rs:337) and take the new ids before the first `UpdateRow` or `DeleteRow` of such a table (`withIds` V/database/DatabaseViewer.svelte:158, `needsIds` V/database/grid.ts:81).
- **Tests**: core unit tests; V/database/grid.test.ts.

### viewers-20 · database-editing · Column meaning in the column dialog — UI
- **Sees and does**: a section "Meaning", closed unless there is a warning: Property; "Class of the values" (Choice, Row, Page, File); "Unit IRI" (Number; "e.g. qudt:GigaBYTE"); for Choice the hint "An option's IRI is set in its row above." and an IRI field per option. "Set class" of a table opens "Class of table {t}" with "What each row is".
- A term field opens a list "Find or type a {label}…": up to 100 terms, then "N more: type to narrow down.", "Use “{typed}”", "None"; also "Reading the vault's ontologies…" and "Nothing matches."
- **Backend**: `UpdateColumn` and `SetTableClass`; terms come from `ontology::read` core/src/ontology.rs:126 for every Ontology object. Port V/database/vocabulary.ts:26-56.
- **Tests**: e2e/database-column-semantics.e2e.ts "shows the Meaning section with the stored property and class", "adds a column of each new type, with its options, unit and meaning", "sets the class of the table", "shows the class of the table".

### viewers-21 · database-semantics · Unresolvable semantic names are kept and reported — UI
- **Sees and does**: the warning ("… unknown prefix "zz" in "zz:gpu"") shows above the grid and in the column or class dialog it belongs to; saving is still possible.
- **Backend**: `Database.warnings` core/src/database.rs:206. They are plain strings; the old app finds those of a column by matching text (`warningsFor` V/database/column-draft.ts:104). A structured warning in core would be safer.
- **Tests**: e2e/database-column-semantics.e2e.ts "keeps a property with an unknown prefix and warns about it in the column dialog".

### viewers-22 · database-editing · Row form on a phone — OUT (phone)
- **But**: the same form is on the desktop too, through "Edit row" in a row's menu (section 7, item 1).
- **Tests**: the "on a phone" cases of e2e/database-viewer-editing.e2e.ts and e2e/database-column-semantics.e2e.ts.

### Database, SHARED
| Id | Spec and requirement | Where it is done | Tests |
|---|---|---|---|
| viewers-23 | database-editing · Row ids | `new_row_id` core/src/database.rs:461; `ids` is never a visible column, so do not draw it | core |
| viewers-24 | database-editing · Canonical file form | `table_csv` core/src/database.rs:413, `write_schema` :441 | core |
| viewers-25 | database-editing · Database files in git | `ensure_gitattributes` in core/src/git | core |
| viewers-26 | database-editing · Tables merge by row in sync | `merge_table_csv` core/src/database.rs:641 | core |
| viewers-27 | database-editing · Column types | `value_fits` core/src/database.rs:493, `Column::fits` :148 | core, shared fixture |
| viewers-28 | database-object · Database layout | core/src/database.rs:61-117 | core |
| viewers-29 | database-object · Reading a database | `database_read_at` core/src/database.rs:277; a bad `schema.toml` is an error to show in place of the grid | core; e2e/database-viewer.e2e.ts |
| viewers-30 | database-semantics · Semantic attributes are optional prefixed names | `resolve_semantic_name` core/src/database.rs:225 | core |
| viewers-31 | database-semantics · IRIs of rows, tables and columns | `database_triples` core/src/semantic/database_graph.rs:52 | core |
| viewers-32 | database-semantics · Rows in the graph | same | core |
| viewers-33 | database-semantics · Values in the graph | same | core |
| viewers-34 | database-semantics · Value class in the graph | same | core |
| viewers-35 | database-semantics · Table shapes in the graph | same | core |

## 3. Canvas

`canvas_read` core/src/canvas.rs:369 and `canvas_edit`
core/src/canvas_edit.rs:65 (a list of `CanvasOp` :22, all or none, with
`base_version`). Daemon: `Call::CanvasRead` core/src/rpc/mod.rs:1071,
`Call::CanvasEdit` :1242.

### viewers-36 · canvas-editor · Opening a canvas — UI
- **Sees and does**: the whole board fitted into view (10% margin), dots in the background, groups behind their cards, colours as stored. Empty: "An empty canvas. Add a text, an object or a link card from the toolbar." (in view mode "An empty canvas.").
- A canvas opens in **view mode**: pan, zoom and links only. Edit mode is the same switch as for pages (bottom right, Ctrl+E). This mode is in no spec.
- Preset colours 1 to 6: light #ef4444 #f97316 #eab308 #22c55e #06b6d4 #a855f7; dark #f87171 #fb923c #facc15 #4ade80 #22d3ee #c084fc; else the stored hex.
- **Backend**: `canvas_read`; an invalid file is an error to show, and the file is not changed. Port V/canvas/flow.ts:65-135 (z-order, groups), V/canvas/cards.ts:20-40.
- **Tests**: e2e/canvas-viewer.e2e.ts "shows the board: cards, the group in its colour, the edges with their labels", "opens in view mode and its zoom buttons work".

### viewers-37 · canvas-editor · Card content — UI
- **Sees and does**: text card: Markdown as in the preview, links work. Object card: icon of the type, title ("Open {title}"), and for a note an excerpt of 280 characters without frontmatter, first heading equal to the title, code, images and markup. Missing: "This object is missing from the vault."; a file that is not a vault link: "Not an object of this vault: {file}". Link card: host and address, a click opens the browser. Group: a dashed box with its label above.
- **Backend**: `Node::object_uuid` core/src/canvas.rs:116; note text by `page_read`. Port `excerpt` V/canvas/cards.ts:53.
- **Tests**: e2e/canvas-viewer.e2e.ts "opens an object from its card"; V/canvas/cards.test.ts. The missing-object card has no e2e case.

### viewers-38 · canvas-editor · Saving — UI
- **Sees and does**: no Save button. Saved 500 ms after the last change, never in the middle of a drag. A canvas changed elsewhere: "The canvas was changed elsewhere, so your last change was not saved. It shows the saved canvas again." Any other failure: "Not saved: {why}", and the saved board is shown again. An outside change appears within 2 s while nothing is being edited.
- Leaving the canvas or quitting saves at once, in at most 3 rounds.
- **Backend**: `canvas_edit` with `base_version`; a stale one starts with `STALE_VERSION` core/src/canvas.rs:428. Port the difference between two boards as operations: `boardOps` V/canvas/flow.ts:267 (order: remove edges, remove nodes, add nodes, update nodes, add edges, update edges; a removed field is null; whole pixels unless unchanged), and the save loop V/canvas/CanvasEditor.svelte:146-240.
- **Tests**: e2e/canvas-viewer.e2e.ts "shows a change an agent made", "saves an edit made again after an outside change", "reloads the board and says so when a save meets a newer canvas", "shows the saved cards and edges again after a reload".

### viewers-39 · canvas-editor · Changing cards — UI
- **Sees and does** (edit mode): drag moves, several selected cards together; a group moves its cards; handles resize (at least 40×30, a group 80×60). Double click on a text card opens "Edit text" (Markdown, Ctrl+Enter or Save). Delete, Backspace or the toolbar button removes the selection; a card takes its edges, a group leaves its cards. Selecting does not raise a card. A card belongs to the smallest group that contains it, worked out again after a move or resize.
- **Backend**: `UpdateNode`, `RemoveNode`. Port `groupParents` and `reparent` V/canvas/flow.ts:65, :342.
- **Tests**: e2e/canvas-viewer.e2e.ts "moves a card by dragging it and connects two cards from a side handle", "deletes a selected card with its edges from the toolbar", "moves a group with its cards"; V/canvas/flow.test.ts. Resizing has no e2e case.

### viewers-40 · canvas-editor · Adding cards — UI
- **Sees and does**: toolbar in edit mode: Text, Object, Link, Edit, Delete, then Zoom in, Zoom out, Fit view (the last three also in view mode).
  - "Add text": Markdown field, "Add"; empty is not accepted.
  - "Add an object": "Search objects…", at most 50, titles that start with the text first, folder shown; no Views and not the canvas itself; "Nothing matches."
  - "Add link": "Web address"; `https://` is added; error "Type a web address, such as example.org."
  - The card appears selected in the middle of the view. Sizes: text 250 wide and 60 to 400 high by length, object 320×200, link 320×100.
- **Backend**: `AddNode`; ids are 16 hex digits and may be left empty for core to fill. Port V/canvas/cards.ts:100-148.
- **Tests**: e2e/canvas-viewer.e2e.ts "adds a text card and an object card from the toolbar and saves them", "adds a link card, refusing an address that is not one".

### viewers-41 · canvas-editor · Edges — UI
- **Sees and does**: four side handles show on hover or selection; drag from one to another card. The edge is a curve with arrows by its ends (default: arrow at the target only). Double click opens "Edge label"; an empty label removes it. A label that is an http(s) IRI or a known prefixed name without spaces is monospace with a dotted underline.
- **Backend**: `AddEdge`, `UpdateEdge`. Port `facingSides`, `sidePoint`, `labelIri` V/canvas/cards.ts:81, :150, :158.
- **Tests**: e2e/canvas-viewer.e2e.ts "moves a card by dragging it and connects two cards from a side handle", "edits an edge label in its dialog".

### viewers-42 · canvas-editor · Moving around the board — UI
- **Sees and does**: drag on empty board or scroll pans; Ctrl+wheel or a pinch zooms; the buttons zoom by 1.2 around the middle; Fit view shows all. Zoom from 0.05 to 4. Double click does not zoom.
- **Backend**: none. Port `zoomViewportAt` V/canvas/flow.ts:327.
- **Tests**: e2e/canvas-viewer.e2e.ts "opens in view mode and its zoom buttons work".

### viewers-43 · canvas-editor (change fix-canvas-pinch-zoom) · Pinch zooms the board, not the interface — UI
- **Sees and does**: Ctrl+wheel or a pinch anywhere in the viewer, also over a card, zooms toward the pointer by `2^(-pixels*0.002)`; the zoom of the interface does not change.
- **Backend**: `pinchWheelFactor` V/canvas/flow.ts:317. If cerbruno gets an interface zoom on Ctrl+wheel, the canvas must take the event first.
- **Tests**: e2e/canvas-viewer.e2e.ts "zooms the board on Ctrl+wheel over a card, not the interface". Task 2.2 of the change says this e2e run was still owed.

### viewers-44 · canvas-editor · Groups and colours are kept — UI
- **Sees and does**: groups and colours are drawn, with no control to make a group or change a colour.
- **Backend**: unknown fields live in `extra` core/src/canvas.rs:110. Send only changed fields, never a whole node rebuilt from the screen.
- **Tests**: e2e/canvas-viewer.e2e.ts "shows the board: cards, the group in its colour, the edges with their labels", "moves a group with its cards"; V/canvas/flow.test.ts.

### viewers-45 · object-creation (change add-canvas-object) · New canvas — UI
- **Sees and does**: New ▸ Canvas makes "Untitled canvas" in the chosen folder, opens it, title in editing.
- **Backend**: `canvas_create` core/src/canvas.rs:446; flow src/lib/stores.svelte.ts:2031.
- **Tests**: e2e/canvas-viewer.e2e.ts "makes a new canvas from the New menu, its title ready to type".

### viewers-46 · canvas-editor · Canvas on a phone — OUT (phone)
- **Tests**: the "on a phone" cases of e2e/canvas-viewer.e2e.ts.

### Canvas, SHARED
| Id | Spec and requirement | Where it is done |
|---|---|---|
| viewers-47 | canvas-object · Canvas storage | `canvas_create` core/src/canvas.rs:446; no file reads as an empty board |
| viewers-48 | canvas-object · Card kinds | `NodeType`, `Node` core/src/canvas.rs:52, :77 |
| viewers-49 | canvas-object · Valid canvas | `Canvas::validate` core/src/canvas.rs:205 |
| viewers-50 | canvas-object · Canonical file form | `to_canonical_json` core/src/canvas.rs:183; array order is z-order |
| viewers-51 | canvas-object · Canvas links in the graph | `canvas_triples` core/src/semantic/graph.rs:129 |
| viewers-52 | canvas-object · Typed edges in the graph | same |
| viewers-53 | canvas-object · Canvas files in git | `ensure_gitattributes` in core/src/git |
| viewers-54 | canvas-object · Canvases merge by card in sync | `merge_canvas` core/src/canvas_merge.rs:48 |
| viewers-55 | object-types · The object types | `ObjectType` core/src/object.rs:17, `label` :66 |
| viewers-56 | object-types · Diffable types | `diffable` core/src/object.rs:92, `text_files` after it |

Tests: unit tests in core.

## 4. Ontology

### viewers-57 · ontology-viewer · Ontologies open in the ontology viewer — UI
- **Sees and does**: title; a line with `prefix:`, the namespace, "N classes · M properties" and "from {source}"; the description. No vocabulary: "This ontology has no readable vocabulary. {why}".
- **Backend**: `ontology::read` core/src/ontology.rs:126 (`OntologyData` :109 has `warning`). There is no daemon call that returns this struct.
- **Tests**: e2e/ontology-viewer.e2e.ts "opens an imported ontology of the old shape from a link, parsed".

### viewers-58 · ontology-viewer · Tree view — UI
- **Sees and does**: section "Classes": rows indented by level with Expand and Collapse, name, the label if it differs, and a count ("Pages annotated with it"). Classes with an outside parent sit in a group with that parent's name; a class with several parents shows under each. Up to 150 classes start expanded, more start collapsed. Then "Properties (N)", which can be collapsed and starts open.
- **Backend**: counts from `ontology::usage` core/src/ontology.rs:393; a failure there is ignored. Port `buildTree`, `initialExpanded`, `visibleRows` V/ontology/ontology.ts:65, :147, :159.
- **Tests**: e2e/ontology-viewer.e2e.ts "shows the class hierarchy of a vault vocabulary, external parents grouped"; V/ontology/ontology.test.ts.

### viewers-59 · ontology-viewer · Card of a class or property — UI
- **Sees and does**: beside the tree; before a selection "Select a class or property to see it here.". Kind (Class, Property, "Not in this vocabulary"), label, name, full IRI with "Copy IRI" (reads "Copied" for 1.5 s), description, Parents, Subclasses (or Parent properties, Subproperties), Domain, Range, Properties with their ranges, and "Pages using it" or "No page of this vault is annotated with it.". A term moves the selection, a page opens.
- **Backend**: port `cardOf` V/ontology/ontology.ts:223.
- **Tests**: e2e/ontology-viewer.e2e.ts "shows a card with properties, and the pages using a class", "opens a page from the card, which brings the editor back".

### viewers-60 · ontology-viewer · Searching the tree — UI
- **Sees and does**: "Search classes and properties" with a clear button; matches name and label, keeps ancestors. "No class matches."
- **Backend**: port `matches`, `filterTree` V/ontology/ontology.ts:118, :125.
- **Tests**: e2e/ontology-viewer.e2e.ts "searches classes and keeps their ancestors".

### viewers-61 · ontology-viewer · Adding a type to a vault-owned vocabulary — UI
- **Sees and does**: "Add type" only when the vault owns the vocabulary. Fields Name, Label, Description, Parent (the selected class is preselected, "None" possible). "name must not be empty"; "use letters, digits, _ and -, starting with a letter". The new class is selected and revealed.
- **Backend**: `ontology::add_type` core/src/ontology.rs:236 takes a prefix. src-tauri/src/ontology.rs:41-65 finds the prefix from the uuid and turns "existing" into the error "{name} is already a type of this vocabulary"; move that to core.
- **Tests**: e2e/ontology-viewer.e2e.ts "adds a type under the selected class".

### viewers-62 · ontology-viewer · Two views, Tree and Schema — UI
- **Sees and does**: buttons Tree and Schema, Tree first; the selection is shared, and selecting reveals the row in the tree.
- **Backend**: port `revealKeys` V/ontology/ontology.ts:171.
- **Tests**: e2e/ontology-viewer.e2e.ts "draws the schema, keeps the selection and selects by tapping a node".

### viewers-63 · ontology-viewer · Schema view — UI
- **Sees and does**: layered drawing, parents on top. Subclass: line with a hollow triangle; property: dashed line with its name. Classes from elsewhere are dimmed and dashed. Pan, zoom from 0.1 to 3; a selected node is centred and shows its card. Datatype and annotation properties are not drawn.
- **Backend**: none. The edges are in V/ontology/ontology.ts:286; the layout is a library's (Cytoscape, "breadthfirst") and has to be written.
- **Tests**: as viewers-62.

### viewers-64 · ontology-viewer · Schema of a large vocabulary — UI
- **Sees and does**: over 150 classes: the selected class and two steps around it; with no selection, the class with most relations. Buttons "Show all N classes" and "Show neighbourhood".
- **Backend**: port `busiestClass`, `schemaOf` V/ontology/ontology.ts:306, :324.
- **Tests**: V/ontology/ontology.test.ts.

### viewers-65 · ontology-management · Ontologies of the old shape are moved on open — UI (a step of opening a vault)
- **Sees and does**: nothing; warnings go to the log.
- **Backend**: `migrate_storage` core/src/ontology.rs:436. The old app calls it at src-tauri/src/lib.rs:518, the daemon at cerboid/src/registry.rs:303. **cerbruno does not call it** (`Vault::open`, cerbruno/src/vault.rs), nor the other open steps at src-tauri/src/lib.rs:497-530.
- **Tests**: core unit tests; e2e/ontology-viewer.e2e.ts "opens an imported ontology of the old shape from a link, parsed".

### viewers-66 · ontology-viewer · Ontology viewer on a phone — OUT (phone)
- **Tests**: the "on a phone" cases of e2e/ontology-viewer.e2e.ts.

### Ontology, SHARED
| Id | Requirement of ontology-management | Where it is done |
|---|---|---|
| viewers-67 | Ontology as Object | `import_with` core/src/ontology.rs:341 |
| viewers-68 | Prefix Mapping | `PrefixMap` core/src/prefix_map.rs:59 |
| viewers-69 | Ontology Object Storage | `vocabulary::write_file` in core/src/vocabulary.rs |
| viewers-70 | Well-known prefixes are built in | `BUILTIN_PREFIXES` core/src/prefix_map.rs:25 |
| viewers-71 | Vault-owned vocabulary namespace | `create` core/src/ontology.rs:196 |
| viewers-72 | Listing an ontology's types | `types` core/src/ontology.rs:160 |
| viewers-73 | Vault-owned ontologies | `create` :196, `add_type` :236. **The spec text is stale**: it names `.cerbo/ontology-map.json` and declarations in `meta.ttl`; the code uses `cerbo.toml` and `ontology.ttl`, as the other requirements say |

Tests: unit tests in core. No screen creates or imports an ontology: that is only in the CLI and the agent tools.

## 5. Images, PDF and other attachments

No spec describes the image viewer, the PDF viewer or their controls; see section 7.

### viewers-74 · visual-zoom · Open a picture or diagram fullscreen — UI
- **Sees and does**: a click on the image or "Fullscreen" covers the window with it. The page preview and agent messages use the same viewer for pictures and drawn diagrams; a picture in a link follows the link.
- **Backend**: `attachment_file_path` core/src/object.rs:1162, `not_downloaded_error` :1202.
- **Tests**: e2e/attachment-viewers.e2e.ts "opens an image attachment fullscreen"; e2e/mermaid-preview.e2e.ts.

### viewers-75 · visual-zoom · Zoom and pan — UI
- **Sees and does**: opens fitted, never above 100%, 16 px margin. Wheel zooms toward the pointer; drag pans; double click toggles between fitted and twice as large. Buttons Zoom out, percentage, Zoom in, Fit to screen, 100%; steps of 1.25; 10% to 1000%. Keys `+` `-` `0`, and `1` for 100% (in code, not in the spec). A window resize fits again. "This picture cannot be shown."
- **Backend**: port src/lib/zoom/zoom-math.ts:23-62.
- **Tests**: e2e/attachment-viewers.e2e.ts "opens an image attachment fullscreen", e2e/mermaid-preview.e2e.ts.

### viewers-76 · visual-zoom · Close the fullscreen viewer — UI
- **Sees and does**: Escape, the close button, or a click (not a drag) on the backdrop. No other hotkey of the app runs while it is open.
- **Backend**: none; the shell must let one layer take all keys.
- **Tests**: as viewers-74.

## 6. Agent panel (belongs to the agent area; listed because the change was given to this one)

### viewers-77 · desktop-agent-panel (change compact-comment-dialog) · A compact comment box — UI
- **Sees and does**: one card: the source ("“{page title}”" or "The agent chat"), the passage in its own scrolling box, a one-line input that grows to four lines, a small send button ("Add to chat context") and Cancel.
- **State**: the code has it (src/lib/agent/CommentDialog.svelte), but both tasks of the change are still unticked, so nobody recorded a check.
- **Tests**: e2e/agent-panel.e2e.ts "comments on a selection through its bubble; the agent gets the passage, the page IRI and the comment", "quotes the agent chat".

### viewers-78 · desktop-agent-panel (change compact-comment-dialog) · Enter sends the comment — UI
- **Sees and does**: placeholder "Comment for the agent… (Enter sends)"; Enter adds and closes, Shift+Enter breaks the line, the button is disabled while the text is blank.
- **Backend**: `commentedQuote` src/lib/agent/composer.ts:107.
- **Tests**: e2e/agent-panel.e2e.ts "sends the comment with Enter and breaks the line with Shift+Enter", "comments from the editor's menu; cancelling adds nothing, an empty comment cannot be added".

### OUT: no screen of this area
| Id | Spec and requirement | Reason |
|---|---|---|
| viewers-79 | agent-database-tools · Listing databases | MCP tool |
| viewers-80 | agent-database-tools · Reading a database | MCP tool |
| viewers-81 | agent-database-tools · Creating a database | MCP tool |
| viewers-82 | agent-database-tools · Editing a database | MCP tool |
| viewers-83 | agent-database-tools · Edit validation | MCP tool, core rules |
| viewers-84 | agent-database-tools · Database writes are judged like every agent write | daemon; the approval card is in the agent area |
| viewers-85 | agent-database-tools · Deleting a database | MCP tool |
| viewers-86 | agent-canvas-tools · Listing canvases | MCP tool |
| viewers-87 | agent-canvas-tools · Reading a canvas | MCP tool |
| viewers-88 | agent-canvas-tools · Creating a canvas | MCP tool |
| viewers-89 | agent-canvas-tools · Editing a canvas | MCP tool |
| viewers-90 | agent-canvas-tools · Canvas writes are judged like other writes | daemon; the approval card is in the agent area |
| viewers-91 | agent-canvas-tools · Canvas tools in the guides | guide text |
| viewers-92 | canvas-import · Obsidian canvases are imported | CLI import |
| viewers-93 | canvas-import · Canvas file cards point at imported objects | CLI import |
| viewers-94 | canvas-import · Wikilinks in text cards | CLI import |
| viewers-95 | canvas-import · Invalid canvas files | CLI import |

An agent edits the same objects while they are open, so the viewers must show
those changes (viewers-38 and section 7, item 2).

## 7. In the code, in no spec of this area

1. viewers-96. **Row form on the desktop**: "Edit row" opens "Edit row · {table}": a labelled field per column, pickers, unit after the field, errors only for changed fields, Save, Cancel, Delete row (V/database/RowFormDialog.svelte, 265 lines).
2. viewers-97. **Reload after outside changes**: a database reloads when the vault's object list changes, unless a cell is being edited (`reloadOnObjects` V/database/grid.ts:116); an ontology does the same unless Add type is open. The event does not fire for every change of a CSV file (it is about object lists: src-tauri/src/index.rs:42-50), so an agent's cell edit may not show until something else reloads the database.
3. **Canvas view mode and edit mode** (viewers-36 and tree-59). The mode is shared with pages.
4. viewers-98. **Image viewer**: size "W × H", button "100%" / "Fit", "Fullscreen", checkerboard behind transparency, "This image cannot be shown." (V/image/ImageViewer.svelte, 117 lines). Tests: e2e/attachment-viewers.e2e.ts "shows an image attachment", "zooms".
5. viewers-99, left out: a PDF opens in its own program. **PDF viewer**: "N pages", Zoom out, a percent button ("Fit width", back to 100%), Zoom in; steps 0.5 0.75 1 1.25 1.5 2 3 of the fitted width; pages drawn when near the screen; "This PDF cannot be shown: {why}" (V/pdf/PdfViewer.svelte, 194 lines; V/pdf/zoom.ts). No text selection or search. Test: "shows every page of a PDF attachment", "zooms".
6. Part of editor-46 and editor-83. **Shift+J and Shift+K** step through the tree rows, attachments included. Test: "steps onto attachments with Shift+J and back with Shift+K".
7. shell-186. **The window title** names the open object. Test: "names the open page in the window title".
8. Part of tree-45, 46, 48 and 49. **Temporary objects** open in the same viewers with a bar "Save to Vault" / "Discard" and another background. Reads and edits choose the store by `ctx_for` (src-tauri/src/temporary.rs:16-27), which core does not have. Tests: e2e/agent-temporary-objects.e2e.ts.
9. Part of git-10 to 12. **History and restore** of a database and an attachment. Tests: e2e/vault-git-object-history.e2e.ts (history area).

## 8. Backend that is not in core or the daemon

| What | Where | Lines | Suggestion |
|---|---|---|---|
| Cell formats: words, pickers, units, links | V/database/cells.ts | 150 | core or a cerbruno module; copy its tests |
| Cell state, notes, labels (value rules are a copy of core) | V/database/types.ts | 290 | port :159-290 only |
| Grid keys and edits | V/database/grid.ts | 123 | cerbruno |
| Column draft, option renames | V/database/column-draft.ts | 154 | better: one core edit for the whole column |
| Pickers, vocabulary, class pages | V/database/pickers.ts, vocabulary.ts, class-pages.ts | 167 | cerbruno |
| Grid actions | V/database/DatabaseViewer.svelte:60-474 | about 410 | cerbruno |
| Board difference, groups, zoom | V/canvas/flow.ts | 358 | `boardOps` beside `apply_ops` in core |
| Card content and geometry | V/canvas/cards.ts | 198 | cerbruno |
| Save, poll, flush | V/canvas/CanvasEditor.svelte:113-240 | about 130 | cerbruno |
| Vocabulary tree, card, schema | V/ontology/ontology.ts | 358 | cerbruno |
| Prefix by uuid, "already a type" | src-tauri/src/ontology.rs:41-65 | 25 | core |
| Busy index gives all pages | src-tauri/src/semantic.rs:403-415 | 13 | the daemon has its own copy |
| One index user at a time | src-tauri/src/semantic.rs:43-66 (`IndexGate`) | 24 | one worker or the daemon |
| Temporary store | src-tauri/src/temporary.rs:16-27 | 12 | core |
| Open in the default application | src-tauri/src/page.rs:363-383 | 21 | `Tx::open_path` of Rune |
| Steps of opening a vault | src-tauri/src/lib.rs:497-530 | 34 | one function in core |
| Choice of viewer and opening | V/registry.ts, src/lib/cerbo-open.ts | 131 | cerbruno |
| Open object and its tabs | src/lib/panel-subject.ts, src/lib/right-panels.ts | 209 | cerbruno |
| Fullscreen zoom | src/lib/zoom/zoom-math.ts | 62 | see below |

## 9. What Rune offers (pinned revision, read from its source, not tried)

- `rune-kit` has, behind the feature `node-graph`, a `NodeGraph` with groups, four-sided ports, curved edges, edge labels, own node views, wheel zoom or pan, and changes for move, connect, remove and select. It has **no resize change**, so card resizing must be added; its connection rules can forbid parallel edges and cycles, and a canvas must allow both (`ConnectionRules`).
- `EditableGrid` behind the feature `table`; `Combobox`, `Dialog`, `DateTimeField` and `Menu`; `ImageZoom` and `Canvas` (`zoom-pan`).
- `rune-image` has a PDF rasterizer that works **only on macOS**; on Linux it answers `Unsupported`. A PDF viewer needs another library, or cerbruno opens PDFs in the default application first.
- Rune can open addresses and paths (`Tx::open_url`, `Tx::open_path`) and has file dialogs.
- cerbruno turns none of these features on yet (`cerbruno/Cargo.toml`).

## 10. Suggested order

1. Opening, viewer choice, header, right-panel subject (viewers-01 to 03, 65).
2. Database: read-only grid, then cells, rows, tables and columns, pickers, meaning.
3. Image and the fullscreen viewer; other attachments and PDF in the default application.
4. Canvas: view mode, then edit mode and saving.
5. Ontology: tree, card, search, Add type; the schema last.
6. PDF inside the window, once a library is chosen.
