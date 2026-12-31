# Inventory: canvas, database, ontology and file viewers

What the native desktop must do in place of `src/lib/viewers/` (canvas,
database, ontology, image, PDF and the viewer registry), written so the area
can be implemented without opening the Svelte code. Checked against the code
on this branch; where a spec and the code differ, section 6 says so.

Conventions:

- Source files are relative to `src/lib/viewers/` unless they start with
  `src/`. Specs are `openspec/specs/<name>/spec.md`, written `name: Requirement`.
  E2e files are in `e2e/specs/vault/`.
- e2e short names: **CV** `canvas-viewer.e2e.ts`, **DV** `database-viewer.e2e.ts`,
  **DE** `database-viewer-editing.e2e.ts`, **DS** `database-column-semantics.e2e.ts`,
  **OV** `ontology-viewer.e2e.ts`, **AV** `attachment-viewers.e2e.ts`; `-` means
  no e2e covers it today.
- **Narrow** is a window narrower than 700 px (`src/lib/layout.ts`,
  `widthClassFor`: narrow < 700, medium < 1000, wide from 1000). It is reached
  by resizing a desktop window, so narrow layouts are ported; only touch
  targets, soft keyboard and system bars are phone-only.
- Weight: 3 = the area is not usable without it, 2 = regularly used, 1 = detail.
- Test ids are the current `data-testid` values. Keep them as the GTK widget
  name (or the accessible id the e2e driver uses).

## 1. Features

### 1.1 Viewer frame, header, images and PDF

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| viewers-01 | Viewer chosen by object | Registry of viewers (`canvas`, `database`, `image`, `ontology`, `pdf`), each with id, label, `matches(object)`, priority (default 0), `editable` (default false; only canvas true). Highest priority match wins, first one on a tie. Image: Attachment with extension png jpg jpeg gif webp avif svg bmp ico. PDF: Attachment with extension pdf. Others match the object type. The extension comes from the file, else from the title; lowercase; a leading dot is not an extension | object-viewers: Viewer plugin contract, Choosing a viewer | registry.ts | AV, DV | 3 | port (static Rust registry; the folder glob and lazy import are web-only) |
| viewers-02 | What opening an object does | Order: page (in the page list) opens in the editor; object with a viewer opens in it; Memory opens in the page editor; other Attachment opens in the default application; View opens in the sidebar; else nothing ("missing"). uuid compared lowercase | object-viewers: Opening through a viewer | src/lib/cerbo-open.ts | DV, AV, CV | 3 | port |
| viewers-03 | Viewer replaces the page editor | An open viewer hides the editor; the window title starts with the object's title followed by ` — `; opening a page brings the editor back. Opening any object also closes a shown diff and the vault-wide history/trash view | object-viewers: Opening through a viewer | ObjectViewer.svelte, src/lib/stores.svelte.ts | DV, AV | 3 | port |
| viewers-04 | Viewer is a history step | Back/Forward step onto viewers as onto pages | object-viewers: Opening through a viewer | src/lib/stores.svelte.ts | CV | 2 | port |
| viewers-05 | Loading and failure of a viewer | "Loading…"; unknown id: `No viewer “{viewer}” is installed.`; failure: `The {label} viewer failed to load: {error}` | object-viewers: Viewer plugin contract | ObjectViewer.svelte | - | 1 | port "Loading…" and errors from reading; the other two cannot occur in a static registry |
| viewers-06 | Header | Icon of the kind, title, then the viewer's own controls at the right | object-viewers: Opening through a viewer | ViewerHeader.svelte | DV | 2 | port |
| viewers-07 | Rename in the header | Click on the title (`viewer-title`) turns it into an entry (`viewer-title-input`), all text selected. Enter or blur saves the trimmed title, Escape cancels; empty or unchanged text changes nothing. The tree row and window title follow | object-viewers: Opening through a viewer; object-creation | ViewerHeader.svelte | CV, DE | 3 | port |
| viewers-08 | New object starts in rename | A just-created canvas or database opens with its title in edit and selected ("Untitled canvas" / "Untitled database") | database-editing: New database; object-creation: New canvas | ViewerHeader.svelte, src/lib/stores.svelte.ts | CV, DE | 2 | port |
| viewers-09 | Open in the default application | Header button "Open in the default application" (`viewer-open-externally`), only for an attachment that has a file | object-viewers | ViewerHeader.svelte | AV | 2 | port |
| viewers-10 | Right panel per kind | Canvas, database and ontology show the tabs Links, Agent, History in this order, no Attachments and no Outline. Links lists backlinks; no "similar notes" section | object-viewers: Right panel per object kind | src/lib/object-kinds | DV, OV | 2 | port |
| viewers-11 | Mode toggle only for canvas | The floating write/preview button and `Ctrl+E` work for pages and for a viewer with `editable` | canvas-editor (code only, see 6) | src/lib/stores.svelte.ts | CV | 2 | port |
| viewers-12 | Image shown fitted | Picture scaled down to the viewer, `image-size` reads `{w} × {h}` in the picture's own pixels | object-viewers | image/ImageViewer.svelte | AV | 3 | port |
| viewers-13 | Image at own size | Button (`image-fit`) labelled "100%" while fitted, "Fit" while at own size (then the area scrolls) | object-viewers | image/ImageViewer.svelte | - | 2 | port |
| viewers-14 | Image fullscreen | Button "Fullscreen" (`image-fullscreen`) or a click on the picture opens the fullscreen viewer | visual-zoom: Open a picture or diagram fullscreen | image/ImageViewer.svelte | AV | 2 | port |
| viewers-15 | Fullscreen viewer: fit | Fitted with a 16 px margin, never enlarged past its own size (a 1×1 picture shows 100%); the percent is `zoom-percent` | visual-zoom | src/lib/zoom/ | AV | 2 | port (shared with the page preview area) |
| viewers-16 | Fullscreen viewer: zoom and pan | Buttons and `+`/`-` step ×1.25; wheel factor `exp(-pixels*0.002)` around the pointer; pinch; drag pans; double click switches 2× and fit; `0` fit, `1` 100%; limits 0.1 to 10 | visual-zoom: Zoom and pan | src/lib/zoom/ | AV | 2 | port |
| viewers-17 | Fullscreen viewer: close | Escape, the close button or a click on the backdrop | visual-zoom: Close the fullscreen viewer | src/lib/zoom/ | AV | 2 | port |
| viewers-18 | Image or PDF without bytes | Not downloaded: `{title} is not downloaded: its bytes are still on the LFS server; the next sync downloads it.`; no file: `{title} has no file.` | object-viewers; vault-git-lfs | registry.ts | vault-git-lfs-offline.e2e.ts | 2 | port |
| viewers-19 | Broken image | `This image cannot be shown.`; the two buttons are hidden | object-viewers | image/ImageViewer.svelte | - | 1 | port |
| viewers-20 | PDF pages | All pages one under another, page 1 fitted to the viewer width minus 40 px, sharp on HiDPI. Pages are drawn only within 600 px of the visible area, placeholders keep page 1's size. `pdf-page-count` reads `1 page` / `{n} pages` | object-viewers | pdf/PdfViewer.svelte | AV | 3 | port |
| viewers-21 | PDF zoom | "Zoom out" / `{n}%` (tooltip "Fit width", `pdf-zoom`, returns to 100%) / "Zoom in"; steps 50, 75, 100, 125, 150, 200, 300 % of the fitted width; a button is disabled at its end. Resizing the window keeps the fit | object-viewers | pdf/PdfViewer.svelte, pdf/zoom.ts | AV | 2 | port |
| viewers-22 | Broken PDF | `This PDF cannot be shown: {error}` | object-viewers | pdf/PdfViewer.svelte | - | 1 | port |
| viewers-23 | Stepping onto viewers | Shift+J / Shift+K in preview mode step onto every tree object, also images, PDFs, databases and canvases, and on from them | object-tree | src/lib/ | AV | 1 | port (owned by the tree area) |

### 1.2 Canvas

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| viewers-24 | Open a canvas | Board with all cards, groups behind, edges with labels, the whole board fitted (padding 0.1) once at opening. `canvas-viewer` carries `data-mode` = `preview` or `write` | canvas-editor: Opening a canvas | canvas/CanvasEditor.svelte | CV | 3 | port |
| viewers-25 | Unreadable canvas | Core's error text in place of the board | canvas-editor: Opening a canvas; canvas-object: Valid canvas | canvas/CanvasEditor.svelte | - | 1 | port |
| viewers-26 | Empty canvas hint | `canvas-empty`: write mode "An empty canvas. Add a text, an object or a link card from the toolbar."; preview "An empty canvas." | canvas-editor: Opening a canvas | canvas/CanvasEditor.svelte | CV | 2 | port |
| viewers-27 | View mode | Opens in the app's current mode. In preview only pan, zoom, fit and following links work; Text/Object/Link/Edit/Delete are absent, a double click opens nothing, cards do not move. Leaving write mode closes an open dialog and drops the selection | none (code only) | canvas/CanvasEditor.svelte | CV | 3 | port |
| viewers-28 | Stacking order | Groups at the back, largest first; other cards in stored order, last on top. Selecting does not raise a card | canvas-editor: Groups and colours are kept | canvas/flow.ts | - | 2 | port |
| viewers-29 | Text card | Markdown rendered (bold, lists, links …), sanitised; `cerbo:` links open the object, web links the browser. Text that does not fit is cut at the card's edge | canvas-editor: Card content | canvas/TextCard.svelte | CV | 3 | port |
| viewers-30 | Object card | Icon of the object's type, title as a button "Open {title}" that opens the object, and for a page the start of its text (max 280 characters, algorithm in 2.6) | canvas-editor: Card content | canvas/FileCard.svelte, canvas/cards.ts | CV | 3 | port |
| viewers-31 | Missing or foreign object card | "This object is missing from the vault." (`canvas-file-missing`); not an object of this vault: `Not an object of this vault: {file}` with `(empty)` when blank | canvas-editor: Card content | canvas/FileCard.svelte | CV | 2 | port |
| viewers-32 | Link card | Globe, host name, and the address as a button `Open {url}` opening the browser; a failure to open is said in the message line | canvas-editor: Card content | canvas/LinkCard.svelte | CV | 2 | port |
| viewers-33 | Group | Box with its label above the top left corner, dashed 2 px border | canvas-editor: Groups and colours are kept | canvas/GroupCard.svelte | CV | 2 | port |
| viewers-34 | Card colours | Stored `"1"`..`"6"` or a hex colour (3, 4, 6, 8 digits); anything else shows no colour. Colour draws the border and tints the fill 10% (group 8%). Presets light/dark: red #ef4444/#f87171, orange #f97316/#fb923c, yellow #eab308/#facc15, green #22c55e/#4ade80, cyan #06b6d4/#22d3ee, purple #a855f7/#c084fc | canvas-editor: Groups and colours are kept | canvas/cards.ts, canvas/CanvasEditor.svelte | CV | 2 | port |
| viewers-35 | Edges | Bezier curve between sides, 1.75 px (2.5 px and primary colour when selected). End arrow unless `toEnd` is `none`; start arrow only when `fromEnd` is `arrow`. Stored colour used. Without stored sides, the facing sides are used (2.6) | canvas-editor: Edges | canvas/CanvasEdge.svelte, canvas/cards.ts | CV | 3 | port |
| viewers-36 | Edges at groups | Existing edges to or from a group are drawn; a group offers no handles, so a new edge cannot end at one | canvas-editor: Edges | canvas/CardFrame.svelte | CV | 1 | port |
| viewers-37 | Edge label | In the middle of the edge, max 16 rem, ellipsis. A label that names a known property (2.6) is monospace, primary colour, dotted underline, tooltip = full IRI | canvas-editor: Edges; canvas-object: Typed edges in the graph | canvas/CanvasEdge.svelte | CV | 2 | port |
| viewers-38 | Background | Dot grid, gap 24 px, moves and scales with the board | none | canvas/CanvasEditor.svelte | - | 1 | port |
| viewers-39 | Pan | Drag on the empty board, or wheel / two-finger scroll | canvas-editor: Moving around the board | canvas/CanvasEditor.svelte | - | 3 | port |
| viewers-40 | Zoom by pinch or Ctrl+wheel | Also over a card. Factor `2^(-pixels*0.002)`, pixels = delta (line ×16, page ×400), around the pointer, clamped to the board; zoom 0.05 to 4. The interface zoom must not react | canvas-editor: Pinch zooms the board, not the interface | canvas/CanvasEditor.svelte, canvas/flow.ts | CV | 3 | port |
| viewers-41 | Zoom buttons and fit | "Zoom in" ×1.2, "Zoom out" /1.2 around the middle (150 ms); "Fit view" ("Fit the board into view", padding 0.1, 200 ms). Always shown. A double click never zooms | canvas-editor: Moving around the board | canvas/CanvasEditor.svelte | CV | 2 | port |
| viewers-42 | Toolbar | Text, Object, Link, separator, Edit, Delete, separator, Zoom in, Zoom out, Fit. Narrow: icons only for the first three | canvas-editor: Adding cards, Canvas on a phone | canvas/CanvasEditor.svelte | CV | 3 | port |
| viewers-43 | Add text card | Dialog "Add text", label "Text of the card (Markdown)", 6 monospace lines, placeholder "Markdown", button "Add" disabled when empty, Ctrl+Enter saves, Escape closes. The card is 250 wide, height from the text (2.6) | canvas-editor: Adding cards | canvas/CanvasTextDialog.svelte | CV | 3 | port |
| viewers-44 | Add object card | Dialog "Add an object" / "Choose the note or object the card shows.", field "Search objects…", list with icon, title ("Untitled" when blank) and folder, "Nothing matches.", "Cancel". Views and this canvas are left out. Titles starting with the query first, then matches in title, type or folder; at most 50. Card 320×200 with `file` = `cerbo:///<uuid>` | canvas-editor: Adding cards | canvas/ObjectPickerDialog.svelte, src/lib/link-picker.ts | CV | 3 | port |
| viewers-45 | Add link card | Dialog "Add link", label "Web address", placeholder "https://example.org". `example.org` is stored `https://example.org`; empty or with a space: "Type a web address, such as example.org." and the dialog stays. Card 320×100 | canvas-editor: Adding cards | canvas/CanvasTextDialog.svelte, canvas/cards.ts | CV | 2 | port |
| viewers-46 | Where a new card goes | Its middle at the middle of the visible board, whole pixels, on top, selected alone. Id = 16 hex digits | canvas-editor: Adding cards | canvas/CanvasEditor.svelte | CV | 2 | port |
| viewers-47 | Move cards | Drag in write mode moves the card, or all selected cards; saved once the drag ends. Only the dragged axis changes | canvas-editor: Changing cards | canvas/CanvasEditor.svelte | CV | 3 | port |
| viewers-48 | Move a group with its cards | Cards wholly inside the group's box move by the same distance (±1 px), others stay. Membership is recomputed after every drag and resize and never saved | canvas-editor: Groups and colours are kept | canvas/flow.ts | CV | 2 | port |
| viewers-49 | Resize a card | Handles on a selected card in write mode; minimum 40×30, group 80×60 | canvas-editor: Changing cards | canvas/CardFrame.svelte | - | 2 | port |
| viewers-50 | Connect cards | Four side handles (`canvas-handle`, `data-side`) on hover, selection or while connecting. Drag from one to any handle of another card adds an edge with both sides stored | canvas-editor: Edges | canvas/CardFrame.svelte | CV | 3 | port |
| viewers-51 | Select | Click selects a card or an edge alone; modifier click and a selection box add more (Svelte Flow defaults: Ctrl/Meta click, Shift+drag). Click on the empty board clears | canvas-editor: Changing cards | canvas/CanvasEditor.svelte | CV | 2 | port |
| viewers-52 | Edit text | Double click on a text card, or Edit with exactly one text card selected: dialog "Edit text", button "Save"; empty text allowed. Size unchanged | canvas-editor: Changing cards | canvas/TextCard.svelte | CV | 3 | port |
| viewers-53 | Edit an edge label | Double click on the label or edge, or Edit with exactly one edge selected: "Edge label", "A known prefixed name such as schema:author also links the two objects in the graph.", label "Label of the edge", placeholder "Label"; trimmed; empty removes the label | canvas-editor: Edges | canvas/CanvasTextDialog.svelte | CV | 2 | port |
| viewers-54 | Delete | Button (tooltip "Delete the selected cards and edges (Delete)") and the keys Delete and Backspace, no confirmation. A card takes its edges with it; a group leaves the cards inside it | canvas-editor: Changing cards | canvas/CanvasEditor.svelte, canvas/cards.ts | CV | 3 | port |
| viewers-55 | Autosave | 500 ms after the last change, as the smallest set of operations (2.6), all or none, with the version last read. Not during a drag. No change, no write | canvas-editor: Saving | canvas/CanvasEditor.svelte, canvas/flow.ts | CV | 3 | port |
| viewers-56 | Unknown fields kept | Fields other tools wrote on cards, edges and the board survive an edit | canvas-object: Canonical file form | canvas/flow.ts, core | CV | 2 | port (core's structs keep them in `extra`) |
| viewers-57 | Save refused as stale | "The canvas was changed elsewhere, so your last change was not saved. It shows the saved canvas again." in the message line (`canvas-message`) and the saved canvas is shown | canvas-editor: Saving | canvas/CanvasEditor.svelte | CV | 3 | port |
| viewers-58 | Other save error | `Not saved: {error}`, then the canvas is read again. The next good save clears the message | canvas-editor: Saving | canvas/CanvasEditor.svelte | - | 2 | port |
| viewers-59 | Outside changes shown | Every 2 s, while the window is visible and nothing is edited, dragged, waiting or in a dialog, the canvas is read; a new version replaces the board, keeping view and selection | canvas-editor: Saving | canvas/CanvasEditor.svelte | CV | 2 | port (a file watcher may replace the poll, see 5) |
| viewers-60 | Save on leaving | Leaving the canvas, switching the vault and quitting save what waits, at most 3 rounds | canvas-editor: Saving | canvas/CanvasEditor.svelte | - | 3 | port |
| viewers-61 | New canvas | New menu "Canvas" creates "Untitled canvas" in the chosen folder and opens it | canvas-object: Canvas storage; object-creation: New canvas | src/lib/stores.svelte.ts | CV | 3 | port |
| viewers-62 | Large boards | More than 200 cards: only the visible ones are kept as widgets | canvas-editor: Opening a canvas | canvas/CanvasEditor.svelte | - | 1 | port (cull always) |
| viewers-63 | Canvas in a narrow window | Toolbar stays on screen (it scrolls sideways when it does not fit), the board fills the rest; dialog buttons stay reachable when the dialog is taller than the window | canvas-editor: Canvas on a phone | canvas/CanvasEditor.svelte | CV | 1 | port |
| viewers-64 | Larger handles for touch | Bigger handles on a coarse pointer | canvas-editor: Canvas on a phone | canvas/CardFrame.svelte | - | 1 | skip: phone only |
| viewers-65 | Import of Obsidian canvases | Done by `cerbo import-vault` in core and cli; the viewer only shows the result | canvas-import: all four | core | - | 1 | skip: no UI, backend unchanged |
| viewers-66 | Canvas storage, validation, merge, graph | All in core; the viewer only shows errors | canvas-object | core/src/canvas*.rs | - | 1 | skip: no UI, backend unchanged |

### 1.3 Database

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| viewers-67 | Open a database | First table shown; "Loading…" until read; core's error on failure. The table selection survives reloads | database-object: Reading a database | database/DatabaseViewer.svelte | DV | 3 | port |
| viewers-68 | Table tabs | One tab per table in stored order (`database-table-tab`): name, row count, class badge (`table-class-tag`, tooltip `Each row is a {class}`) | database-object: Reading a database; database-editing: Column meaning in the column dialog | database/DatabaseViewer.svelte | DV, DS | 3 | port |
| viewers-69 | Empty states | "This database has no tables." / "This table has no columns." / "No rows." | database-object | database/DatabaseViewer.svelte | - | 1 | port |
| viewers-70 | Column headers | Name (`.col-name`) and type label: Text, Number, "Yes / no", Date, "Date and time", Duration, URL, Email, Choice, `→ {table}` for a ref, Page, File; plus " (several)" when multiple. The id column is hidden | database-editing: Column types, Row ids | database/DatabaseViewer.svelte | DV | 3 | port |
| viewers-71 | Text and number cells | Numbers right aligned with the unit after a space (`137 EUR`) | database-editing: Number units | database/CellValue.svelte, database/cells.ts | DV, DS | 3 | port |
| viewers-72 | Yes / no cells | Check mark for true, nothing for false; accessible text yes / no | database-editing: Column types | database/CellValue.svelte | DE | 2 | port |
| viewers-73 | Date-time and duration cells | `YYYY-MM-DD HH:MM` in local time; duration in words `2 h 30 min` (units y mo w d h min s) | database-editing: URL, email, date-time and duration cells | database/cells.ts | DS | 2 | port |
| viewers-74 | URL and email cells | Link that opens the browser or `mailto:`; clicking the link neither selects nor edits | database-editing: URL, email, date-time and duration cells | database/CellValue.svelte | DS | 2 | port |
| viewers-75 | Row, page and file cells | A row shows its first non-empty visible value, else "(empty row)"; a page its title as a link that opens it; a file its name | database-editing: Ref and page cells | database/types.ts | DV, DE, DS | 3 | port |
| viewers-76 | Several values | Chips in stored order (`cell-chips`), one stored line each | database-editing: Multiple values | database/CellValue.svelte | DS | 2 | port |
| viewers-77 | Marked cells | Wrong stored values are kept, shown and marked with a tooltip: `does not fit: expected {…}`, "page not found", "attachment not found", "row not found", `not a {class}` | database-editing: Invalid stored cells, Ref and page cells | database/types.ts | DS | 2 | port |
| viewers-78 | Unresolved semantic names | Core's warnings under the grid (`database-warnings`); in the column dialog only those of the column, in the class dialog those of the table | database-semantics: Unresolvable semantic names are kept and reported | database/DatabaseViewer.svelte, database/column-draft.ts | DS | 1 | port |
| viewers-79 | Select a cell | Click selects; a click on a yes/no cell also toggles it. While another cell is edited a click only ends that edit | database-editing: Editing in the grid | database/DatabaseViewer.svelte | DE | 3 | port |
| viewers-80 | Grid keys | Arrows (stop at the edge), Home/End (first/last column of the row), Tab / Shift+Tab (next/previous cell, across rows, nothing past the ends), Enter or F2 edit, Space toggles yes/no | database-editing: Editing in the grid | database/grid.ts | DE | 3 | port |
| viewers-81 | Typing starts editing | A character without Ctrl/Alt/Meta replaces the value; for row, page, choice, file and date-time cells it only opens the editor; on yes/no it does nothing | database-editing: Editing in the grid | database/grid.ts | DE | 2 | port |
| viewers-82 | Edit in place | Double click, Enter or F2; caret at the end. Enter saves and keeps the cell selected; Tab saves and moves; blur saves; Escape drops the change. Placeholders `YYYY-MM-DD`, `h:mm or PT2H30M` | database-editing: Editing in the grid | database/DatabaseViewer.svelte | DE | 3 | port |
| viewers-83 | Refused value | `{column}: expected {…}` in `database-message`; the editor stays open with the text; nothing is written | database-editing: Strict cell edits | database/types.ts, core | DE | 3 | port |
| viewers-84 | Typed forms made canonical | `137 EUR` stored `137` (unit suffix, any case); `2:30` stored `PT2H30M`, `0:00` as `PT0S`, `pt5m` uppercased; a date-time keeps its stored form if unchanged and gets the local offset if it had one | database-editing: Number units; URL, email, date-time and duration cells | database/cells.ts | DS | 2 | port |
| viewers-85 | Date-time editor | Date and time field in local time; Tab walks its parts, leaving it saves | database-editing: URL, email, date-time and duration cells | database/DatabaseViewer.svelte | - | 2 | port |
| viewers-86 | Picker | For choice, row, page and file cells (`ref-picker`): search "Search…" (substring), "None" first, arrows, Enter, Escape | database-editing: Ref and page cells, Enum cells and options | database/RefPicker.svelte | DE, DS | 3 | port |
| viewers-87 | Page picker narrowed by class | Only pages of the column's class or a subclass; until the index answers, all pages with the reason as a note (`ref-picker-note`), asked again up to 5 times, 1 s apart | database-editing: Ref and page cells | database/class-pages.ts | DS | 2 | port |
| viewers-88 | Create a page from the picker | `Create «{title}» as {class}` when no page has the typed title (case ignored); the page is made at the root and chosen | database-editing: Ref and page cells | database/CellPicker.svelte | DS | 2 | port |
| viewers-89 | Add a file from the picker | "Add a file…" opens the file dialog and stores the file as an attachment in the database's folder | database-editing: Ref and page cells | database/CellPicker.svelte | DS | 2 | port |
| viewers-90 | Editor for several values | `multi-picker`: chips with buttons "Move {v} earlier", "Move {v} later", "Remove {v}"; "Add" opens the picker without "None" and without the values already chosen (it is open at once for an empty cell); "Done" saves, Escape drops the changes | database-editing: Multiple values | database/CellPicker.svelte | DS | 2 | port |
| viewers-91 | Add row | "Add row" appends a row with a UUIDv7 id and edits its first cell | database-editing: Rows, Row ids | database/DatabaseViewer.svelte | DE | 3 | port |
| viewers-92 | Row menu | Handle at the row start, `Row {n} actions`: "Edit row", "Delete row" | database-editing: Rows | database/DatabaseViewer.svelte | DE | 2 | port |
| viewers-93 | Delete row | "Delete row?" / `"{label}" is removed from table {t}.` / "Delete"; label = first non-empty value or "this row" | database-editing: Rows | database/DatabaseViewer.svelte | DE | 2 | port |
| viewers-94 | Row form | "New row · {table}" or "Edit row · {table}": a labelled field per column with the editor of its type, unit beside a number, duration in words. Only changed fields are checked. "Delete row" (existing), "Cancel", "Save" ("Saving…"); the error is in `row-form-error`. Wide: from the row menu; narrow: a tap on a row and "Add row" open it, nothing is written before Save | database-editing: Row form on a phone | database/RowFormDialog.svelte | DE, DS | 2 | port |
| viewers-95 | Tables without ids | Before the first row edit of such a table its ids are written (`assignIds`) | database-editing: Ids for a table without them | database/DatabaseViewer.svelte | - | 1 | port |
| viewers-96 | Add table | "+" "Add table": core names it `Table`, `Table 2`, … with a text column `Name`; it is selected | database-editing: Tables | database/DatabaseViewer.svelte | DE | 2 | port |
| viewers-97 | Rename table | Menu on the selected tab, `Table {name} actions`; dialog as in 3.4; core refuses bad or taken names | database-editing: Tables | database/DatabaseViewer.svelte | DE | 2 | port |
| viewers-98 | Set the class of a table | "Set class": "Class of table {t}", field "What each row is", "Save"; nothing saved before Save | database-editing: Column meaning in the column dialog | database/TableClassDialog.svelte | DS | 1 | port |
| viewers-99 | Delete table | "Delete table?" / `Table {name} and all its rows are deleted.`; refused when a column points to it | database-editing: Tables | database/DatabaseViewer.svelte | DE | 2 | port |
| viewers-100 | Add column | "+" "Add column", dialog "Add column": Name, Type, "Points to table" (row type), "Several values" (choice, row, page, file), "Unit" (number, placeholder "GiB, EUR…"), "Options" (choice), "Meaning". Checks: "name must not be empty", `"id" is reserved for the row ids`, "choose the table it points to". If only the second step fails: "The column was added, but its settings were refused: {error}" | database-editing: Columns | database/ColumnDialog.svelte | DE, DS | 3 | port |
| viewers-101 | Edit column | Menu `Column {name} actions`, "Edit column": dialog "Edit column {c}", the same fields without the name; "Save" | database-editing: Changing a column type | database/ColumnDialog.svelte | DE, DS | 2 | port |
| viewers-102 | Type change refused | Core's text in the dialog, for example `column "title" keeps its type: 2 cells do not fit a number, such as 137 or -1.5e3, starting with "…"`; nothing converted | database-editing: Changing a column type | core | DE | 2 | port |
| viewers-103 | Text to choice | Without options given, the distinct values become the options in order of appearance | database-editing: Changing a column type | core | DS | 1 | port (core does it) |
| viewers-104 | Options editor | Rows with value, "Move option {n} up" / "Move option {n} down", "Remove option {n}"; "Add option" adds and focuses a row, Enter adds one too; blank rows ignored; `duplicate option "x"`, "an option needs a value" | database-editing: Enum cells and options | database/ColumnDialog.svelte, database/column-draft.ts | DS | 2 | port |
| viewers-105 | Rename options | Cells follow. Swaps go through a temporary name; if anything fails the renames made are undone (2.6) | database-editing: Enum cells and options | database/column-draft.ts | DS | 2 | port |
| viewers-106 | Delete a used option | Refused: `option "x" cannot be deleted: {n} cells use it` | database-editing: Enum cells and options | core | DS | 1 | port |
| viewers-107 | Turn "Several values" off | Refused while a cell holds several: `column "c" stays multiple: the cell of row {id} holds {n} values` | database-editing: Multiple values | core | DS | 1 | port |
| viewers-108 | Column meaning | Collapsed section "Meaning", opened at once when the column has warnings: "Property", "Class of the values" (choice, row, page, file), "Unit IRI" (number, "e.g. qudt:GigaBYTE"), an IRI field per option | database-editing: Column meaning in the column dialog | database/ColumnDialog.svelte | DS | 2 | port |
| viewers-109 | Term picker | Terms of every ontology of the vault, at most 100 listed: `Find or type a {label}…`, "Reading the vault's ontologies…", "Nothing matches.", "None", `Use “{typed}”`, `{n} more: type to narrow down.` | database-editing: Column meaning in the column dialog | database/TermPicker.svelte, database/vocabulary.ts | DS | 2 | port |
| viewers-110 | Rename and delete column | "Rename column" (3.4); "Delete column?" / `Column {c} and its values in every row of {t} are deleted.` | database-editing: Columns | database/DatabaseViewer.svelte | DE | 2 | port |
| viewers-111 | Outside changes | Read again whenever the vault's objects change, except while a cell is edited | database-editing: Strict cell edits | database/grid.ts | - | 2 | port |
| viewers-112 | Row gone meanwhile | An error with "no longer exists" ends the edit, reloads and shows the error | database-editing: Rows | database/grid.ts | - | 1 | port |
| viewers-113 | New database | New menu "Database" creates "Untitled database" with table `Table` and column `Name` | database-editing: New database | src/lib/stores.svelte.ts | DE | 3 | port |
| viewers-114 | Found in search | Search lists databases with the type "Database" and opens them in the viewer | object-viewers: Opening through a viewer | src/lib/search-results.ts | DV | 2 | port (owned by search) |
| viewers-115 | Database in a narrow window | The grid scrolls both ways; "Add row", menus and dialog buttons stay reachable | database-editing: Row form on a phone | database/DatabaseViewer.svelte | DE, DS | 1 | port |
| viewers-116 | CSV form, merge by row, graph | In core | database-editing; database-object; database-semantics | core/src/database*.rs | - | 1 | skip: no UI, backend unchanged |

### 1.4 Ontology

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| viewers-117 | Open an ontology | Read only, in the Tree view, from links, tree and search | ontology-viewer: Ontologies open in the ontology viewer | ontology/OntologyViewer.svelte | OV | 3 | port |
| viewers-118 | Facts line | Prefix as `my:`, namespace, `{n} classes · {m} properties`, `from {source}` when imported; the description below | ontology-viewer: Ontologies open in the ontology viewer | ontology/OntologyViewer.svelte | OV | 2 | port |
| viewers-119 | No vocabulary | "This ontology has no readable vocabulary. {warning}" with core's reason | ontology-viewer; ontology-management | ontology/OntologyViewer.svelte | - | 1 | port |
| viewers-120 | Tree / Schema switch | Two toggle buttons (icons only when narrow); both views share one selection | ontology-viewer: Two views, Tree and Schema | ontology/OntologyViewer.svelte | OV | 3 | port |
| viewers-121 | Class tree | Section "Classes". Declared roots, then a group per undeclared parent; a class with several parents under each; siblings by name without case. Each row: name, label if it differs, "Expand"/"Collapse" | ontology-viewer: Tree view | ontology/ontology.ts | OV | 3 | port |
| viewers-122 | What is open at first | All rows up to 150 classes, none above | ontology-viewer: Tree view | ontology/ontology.ts | - | 1 | port |
| viewers-123 | Usage count | Number of pages annotated with the class ("Pages annotated with it"), when any; appears after the tree; a failing index is ignored | ontology-viewer: Tree view | ontology/OntologyViewer.svelte | OV | 2 | port |
| viewers-124 | Property list | `Properties ({n})`, collapsible, open at first | ontology-viewer: Tree view | ontology/OntologyViewer.svelte | OV | 2 | port |
| viewers-125 | Search | "Search classes and properties" with "Clear search"; name or label contains the text; ancestors of a match stay, everything open; "No class matches." / "No classes." | ontology-viewer: Searching the tree | ontology/ontology.ts | OV | 2 | port |
| viewers-126 | Card | Beside the view. "Class", "Property" or "Not in this vocabulary"; title, name, IRI, comment, "Parents" / "Parent properties", "Subclasses" / "Subproperties", "Domain", "Range", "Properties" (`my:ingredient → my:Food`). Placeholder "Select a class or property to see it here." | ontology-viewer: Card of a class or property | ontology/OntologyCard.svelte | OV | 3 | port |
| viewers-127 | Links on the card | Every term selects it, opening its ancestors in the tree; undeclared terms get a card too | ontology-viewer: Card of a class or property | ontology/OntologyViewer.svelte | OV | 2 | port |
| viewers-128 | Copy IRI | "Copy IRI", shows "Copied" for 1.5 s | ontology-viewer: Card of a class or property | ontology/OntologyCard.svelte | - | 1 | port |
| viewers-129 | Pages using a class | "Pages using it": titles that open the page; "No page of this vault is annotated with it." | ontology-viewer: Card of a class or property | ontology/OntologyCard.svelte | OV | 2 | port |
| viewers-130 | Schema drawing | Rounded boxes with short names (own prefix dropped), undeclared ones dashed and dimmed; subclass edges with a hollow triangle to the parent; property edges dashed, open arrow, labelled; parents on top | ontology-viewer: Schema view | ontology/SchemaView.svelte | OV | 2 | port |
| viewers-131 | Schema pan, zoom, select | Drag, wheel and pinch, zoom 0.1 to 3; fitted with 24 px at first; a click on a node selects it and shows its card; a selection from elsewhere is centred | ontology-viewer: Schema view | ontology/SchemaView.svelte | OV | 2 | port |
| viewers-132 | Large vocabulary | Above 150 classes only two steps around the selection, or around the class with most edges; button `Show all {n} classes` / "Show neighbourhood" | ontology-viewer: Schema of a large vocabulary | ontology/ontology.ts | - | 2 | port |
| viewers-133 | Add type | Only for a vocabulary the vault owns. "Name" (placeholder "Recipe"), "Label", "Description", "Parent" ("None" or a class, the selected class at first), "Add", "Cancel". "name must not be empty"; "use letters, digits, _ and -, starting with a letter"; core's refusal is shown in the dialog. The new class is selected and revealed | ontology-viewer: Adding a type to a vault-owned vocabulary | ontology/AddTypeDialog.svelte | OV | 2 | port |
| viewers-134 | Outside changes | Read again when the vault's objects change, not while the dialog is open; a selection that is gone is dropped | ontology-viewer | ontology/OntologyViewer.svelte | - | 1 | port |
| viewers-135 | Ontology in a narrow window | Tree view: the card fills the viewer with "Back"; Schema view: the card is a sheet with a close button | ontology-viewer: Ontology viewer on a phone | ontology/OntologyViewer.svelte | OV | 1 | port (`AdwNavigationSplitView`, `AdwBottomSheet`) |
| viewers-136 | Old ontologies moved on opening a vault | Core's migration runs at vault open; its warnings are logged | ontology-management: Ontologies of the old shape are moved on open | src-tauri/src/lib.rs, core | OV | 2 | port (call it, see 2.4) |
| viewers-137 | Import, prefix map, type listing | CLI, MCP and core only | ontology-management | core | - | 1 | skip: no desktop UI, backend unchanged |

## 2. Backend

The native app links `cerbo_core` and calls it directly. All of these calls
read or write files, so none may run on the GTK main thread
(`gio::spawn_blocking` or a relm4 command); the result returns as a message.
No viewer of this area uses a daemon RPC.

### 2.1 Tauri commands and what is behind them

"Context" is which `CerboContext` the command uses: *vault* = the open vault,
*object* = `ctx_for` (2.3), which also finds temporary objects.

| command | arguments | context | core function | returns |
|---|---|---|---|---|
| `canvas_read` | `uuid` | object | `canvas::canvas_read(ctx, uuid)` | `CanvasObject { uuid, title, version, canvas }` (JSON: board fields flat) |
| `canvas_edit` | `uuid, ops, baseVersion?` | object | `canvas_edit::canvas_edit(ctx, uuid, Vec<CanvasOp>, Option<&str>)` | `CanvasEditResult { canvas, added }` |
| `canvas_create` | `title, virtualPath?` | vault | `canvas::canvas_create` | uuid; the New menu uses `object_create` instead |
| `database_read` | `uuid` | object | `database::database_read(ctx, uuid)` | `Database { uuid, title, tables, warnings }` |
| `database_edit` | `uuid, edit` | object | `database_edit::database_edit(ctx, uuid, DatabaseEdit)` | `EditResult { database, row_id, table }` |
| `ontology_read` | `uuid` | vault | `ontology::read(ctx, uuid)` | `OntologyData` |
| `ontology_usage` | `uuid` | vault | `ontology::usage(&VaultContext, uuid, IndexOptions::default())`, waiting on the index gate | class IRI to page uuids |
| `ontology_add_type` | `uuid, name, label?, comment?, parent?` | vault | `ontology::add_type(ctx, prefix, …)` after the lookup in 2.3 | IRI |
| `object_create` | `objectType, title, virtualPath?` | vault | `object::object_create_typed(ctx, type, title, path, runner)` | uuid |
| `object_rename` | `uuid, title` | object | `object::object_rename(ctx, uuid, title)` | - |
| `vault_objects_list` | `vaultId` | vault | `vault::list_vault_objects(ctx, &vault_path)` | uuid, title, type, attachment file of every object; owned by the tree area |
| `page_read` | `uuid` | object | `page::page_read` | Markdown, for the excerpt of object cards |
| `pages_of_class` | `class` | vault | `class_pages::pages_of_class(&vault_ctx, ctx, class)`; when the gate is taken `class_pages::all_pages(ctx, "the index is busy, so all pages are listed")` | `ClassPages { pages, filtered, note }` |
| `page_create_of_class` | `title, class, virtualPath?` | vault | `class_pages::page_create_of_class` | uuid |
| `attachment_add` | `uuid, srcPath` | vault | `object::attachment_add(ctx, uuid, path)` (folder of object `uuid`) | uuid |
| `attachment_open` | `uuid` | vault | `object::attachment_file_path`, refused with `object::not_downloaded_error`, then the system opener | - |
| `attachment_bytes` | `uuid` | vault | same two checks, then the file | bytes, for PDF |

Webview-only pieces and their replacement: `convertFileSrc` (asset protocol)
becomes the file path itself; `plugin-opener.openUrl` becomes
`gtk::UriLauncher`; opening a file becomes `gtk::FileLauncher`;
`plugin-dialog.open({multiple: false, directory: false})` becomes
`gtk::FileDialog::open`.

`CanvasOp` variants: `AddNode{node}`, `UpdateNode{id, fields}`,
`RemoveNode{id}`, `AddEdge{edge}`, `UpdateEdge{id, fields}`, `RemoveEdge{id}`.
In `fields` a value replaces and `null` removes; `id` and `type` cannot
change. `DatabaseEdit` variants: `AddTable`, `RenameTable`, `DeleteTable`,
`AddColumn`, `RenameColumn`, `SetColumnType` (alias, not used by the UI),
`UpdateColumn`, `RenameOption`, `SetTableClass`, `DeleteColumn`, `AddRow`,
`UpdateRow`, `DeleteRow`, `AssignIds`. In `UpdateColumn` an absent attribute
stays and an empty string clears it.

### 2.2 Events

| event | payload | meaning here |
|---|---|---|
| `vault-objects-changed` | `{ vaultId }` | From the file watcher (`src-tauri/src/index.rs`, `objects_change_worker`), one per burst. Object, page and view lists and the prefix map are loaded again; the database and ontology viewers then read their object again. The canvas does not use it: it polls |
| guide warning (`GUIDE_WARNING_EVENT`) | list of strings | Warnings core collected during a write, shown by the app shell |

### 2.3 Logic in `src-tauri` that core lacks

1. **`ctx_for`**, `src-tauri/src/temporary.rs:16-27`. The store that holds an object:
   `vault_identity::read(&vault.config_dir)` gives the vault id;
   `temporary::root(&vault.cache_dir, &id)` the temporary store; if
   `temporary::holds(&temp_ctx, uuid)` use
   `CerboContext { config_dir: root, cache_dir: vault.cache_dir }`, else the vault.
2. **`off_main_reporting`**, `src-tauri/src/lib.rs:94-113`. Runs a write off the main
   thread inside `guide::collecting_warnings(work)` and reports the warnings.
3. **`IndexGate`**, `src-tauri/src/semantic.rs:43` and below. A `Mutex<()>` that
   queues this process's use of the semantic index, because the index lock
   refuses a second handle even within one process. `hold()` waits (usage),
   `try_hold()` returns at once (page picker). One gate for the whole app.
4. **Prefix of an ontology**, `src-tauri/src/ontology.rs:53-66`. Find in
   `PrefixMap::load(&ctx.config_dir)?.prefixes` the entry whose `ontology` is
   the uuid, else "this ontology has no prefix in the vault's map, so types
   cannot be added to it". After `add_type`, `existing == true` is an error:
   `{name} is already a type of this vocabulary`.

### 2.4 On opening a vault

`ontology::migrate_storage(&page_ctx)` runs at `src-tauri/src/lib.rs:518`, each
warning only logged. Without it an ontology of the old shape opens empty.

### 2.5 Pure logic to take from core, not to port again

- `database::value_fits`, `expected_value`, `page_link_uuid`, `Column::fits`,
  `Column::values` replace the regular expressions of `database/types.ts`.
- `database::resolve_semantic_name`, `prefix_map::PrefixMap::resolve`.
- `canvas_edit::apply_ops` (pure) to test that computed operations give the
  board on screen.
- `semantic::graph::edge_predicate(label, &PrefixMap)` is exactly the label
  rule, but `graph` is a private module and the function is not re-exported.
  Either re-export it (one line in core) or port the rule below.

### 2.6 TypeScript logic to port

Total about 1,950 lines of TypeScript without components. Port it into plain
Rust modules without GTK, together with its unit tests
(`cards.test.ts`, `flow.test.ts`, `cells.test.ts`, `types.test.ts`,
`grid.test.ts`, `column-draft.test.ts`, `vocabulary.test.ts`,
`ontology.test.ts`, `registry.test.ts`; `core/tests/fixtures/database-values.json`
is the shared fixture of the value rules).

**Canvas, `canvas/flow.ts` (358 lines) and `canvas/cards.ts` (198 lines)**

- *Group of a card*: the group of smallest area whose box wholly contains the
  card's box (touching edges count). For a group, the parent must have a
  strictly larger area. Svelte Flow needed relative positions; natively keep
  absolute positions and, when a group drag starts, collect its descendants
  and move them by the same distance.
- *Draw order*: groups by falling area, then other cards in stored order.
- *Operations of a save* (`boardOps(base, now)`), in this order:
  1. `RemoveEdge` for edges gone, except those of removed cards;
  2. `RemoveNode` for cards gone;
  3. `AddNode` for new cards;
  4. `UpdateNode` with the changed fields only (removed field = `null`);
  5. `AddEdge`; 6. `UpdateEdge` in the same way.

  Coordinates and sizes: the stored value when it differs by less than 1e-6,
  else rounded to whole pixels, so fractional stored values are not rewritten.
- *Save loop*: any change restarts a 500 ms timer. When it fires: if a save is
  running or a card is dragged, restart it; compute the operations; none, stop;
  skip when `version|ops` equals the last one sent successfully (the version
  is part of it, so the same edit made again after an outside change is sent);
  send with `base.version`. Success: the result becomes `base`; the board on
  screen is not replaced. Failure: forget the last sent, set the message, read
  the canvas again. Stale is an error starting with `canvas::STALE_VERSION`
  ("the canvas changed since it was read").
- *Leaving*: up to 3 times: wait for the running save; stop when no timer runs
  and there are no operations; else save now, even during a drag.
- *Outside changes*: skipped while a timer runs, a save runs, a dialog is open
  or a card is dragged, checked again after the read; nothing happens when the
  version is the same or unsaved operations exist.
- *Zoom at a point*: `z' = clamp(z*f, 0.05, 4)`, `k = z'/z`,
  `offset' = at - (at - offset)*k`.
- *Facing sides*: `dx, dy` between the middles, target minus source. If
  `|dx| >= |dy|`: right to left when `dx >= 0`, else left to right; otherwise
  bottom to top when `dy >= 0`, else top to bottom. A side that is stored is
  kept, only the missing one is computed.
- *Bezier* (Svelte Flow's `getBezierPath`, curvature 0.25): each control point
  leaves its end along the side's direction by `0.5*d` when `d >= 0`, else
  `0.25*25*sqrt(-d)`, where `d` is the distance to the other end along that
  direction. The label sits at t = 0.5: `(p0 + 3*c0 + 3*c1 + p1) / 8`.
- *New text card height*: `clamp(24*lines + 36, 60, 400)`, a line counting as
  `max(1, ceil(chars/32))` lines.
- *Deleting*: remove the cards, their edges and the selected edges. Cards
  inside a removed group keep their absolute position.
- *Web address*: trimmed; empty or with white space is refused; without a
  scheme (`[a-z][a-z0-9+.-]*:`) `https://` is put before it.
- *Label IRI*: trimmed; an `http(s)://` IRI, bare or in `<>`, without spaces
  and ``<>"{}|^`\``; or `prefix:local` with a known prefix and a non-empty
  local part without spaces.
- *Excerpt* (`excerpt(markdown, title, 280)`): drop the frontmatter; drop the
  first `# ` heading when it equals the title; code fences and images become a
  space; links become their text, wikilinks their label or target; strip
  heading, quote, list and checkbox markers at line starts; remove `*_~` and
  backticks; collapse white space. When longer than 280, cut there, back to
  the last space if that is past 60% of the limit, and add `…`.

**Object picker, `src/lib/link-picker.ts:263-348`**: candidates sorted by
lowercase title; an empty query gives the first 50; otherwise titles starting
with the query, then entries whose title, type or virtual path contain it
(within one field), 50 in all. The page editor's link picker uses the same
index: write it once.

**Database, `database/cells.ts` (150), `types.ts` (290), `grid.ts` (123),
`column-draft.ts` (154), `pickers.ts` (74), `vocabulary.ts` (56),
`class-pages.ts` (37)**

- *Duration in words*: the parts in order with units `y mo w d h min s`,
  joined by spaces; not a duration, shown as stored.
- *Duration editor*: starts with `h:mm` when the value has only hours and
  minutes (no seconds or zero), else the ISO form. Typed `h+:mm` (minutes
  00-59) becomes `PT{h}H{m}M` without zero parts, `0:00` becomes `PT0S`; text
  starting with p or P is uppercased; anything else is stored as typed and so
  refused.
- *Date-time editor*: shows local `YYYY-MM-DDTHH:MM`; a value with an offset is
  converted. On save: unchanged, the original text; the original had an
  offset, the new local time with the local offset at that date; else without.
- *Unit*: strip the column's unit from the end of the typed text, any case,
  only when something is left.
- *Saving a cell*: canonical form; equal to the stored one, just close; check
  form and existence of rows, pages and files here, refuse with
  `{column}: expected {expected_value}`; `AssignIds` if any id is empty; then
  `UpdateRow` with this one cell. After `AssignIds` take the row's new id.
- *Row label*: the first non-empty value of the row in column order, else
  "(empty row)".
- *Tab*: index `row*columns + column ± 1`; outside the grid the cell stays.
- *Column dialog to edits*: new column = `AddColumn`, then `UpdateColumn` when
  anything beyond name, type and ref is set. What does not apply to the type
  is sent cleared.
- *Option renames* (`renameSteps`): repeatedly take a rename whose target is not
  a current value; if none is left there is a cycle, so rename its first member
  to `{from} (renaming)` (then `(renaming 2)`, …) and queue the second half.
  Renames go before the `UpdateColumn`; on an error undo the made ones in
  reverse. A rename already made by an earlier try is skipped (`from` gone and
  `to` present).
- *Warnings of a column*: those starting `table "t" column "c" `, of a table
  class those starting `table "t" class:`, without the `table … ` head.
- *Terms*: classes and properties of every Ontology object (unreadable ones
  left out), stored as `prefix:name` when the name has a prefix, else `<IRI>`;
  first one per value; sorted; the label is a hint when it differs.
- *Pages of a class*: read for each class of a `page` column when pages or
  objects change and when such a cell is edited; up to 5 more tries, 1 s
  apart, while `filtered` is false. `not a {class}` is shown only when the
  answer was filtered.

**Ontology, `ontology/ontology.ts` (358 lines)**

- *Tree*: a class with declared parents is under each of them; else with
  undeclared parents under a group per parent (key `ext:<iri>`); else a root.
  Roots by name, then groups by name; children by name, case ignored. A row's
  key is its IRI path joined with `>`; a class already on the path is skipped,
  which ends cycles.
- *Search*: keep a node that matches or has a kept child; a group's own name
  does not match.
- *Reveal*: open the keys above the first row of the class.
- *Schema edges*: class to each parent; for each property that is not
  `datatype` or `annotation`, each domain to each range, except ranges in the
  XSD namespace and `rdfs:Literal`. Nodes: the classes plus every end of an
  edge. The own prefix is dropped from labels.
- *Neighbourhood* (more than 150 classes): breadth first over the edges in both
  directions, two steps, from the selection or else from the class with the
  highest degree (first one on a tie).

**Fullscreen viewer, `src/lib/zoom/zoom-math.ts` (62 lines)**: fit scale
`min(1, room/size)` with 16 px margins, `zoomAt` as above with limits 0.1 to 10.

## 3. User-visible strings

Section 1 quotes labels where they matter. This section adds those e2e tests
select or compare, by surface.

### 3.1 Test ids and attributes the suite uses

- Header: `viewer-title`, `viewer-title-input`, `viewer-open-externally`.
- Canvas: `canvas-viewer` (`data-mode`), `canvas-toolbar`, `canvas-board`,
  `canvas-empty`, `canvas-message`, `canvas-card` (`data-card-id`),
  `canvas-text`, `canvas-group-label`, `canvas-file-title`,
  `canvas-file-excerpt`, `canvas-file-missing`, `canvas-handle` (`data-side`),
  `canvas-edge-label` (`data-edge-id`), `canvas-add-text`,
  `canvas-add-object`, `canvas-add-link`, `canvas-edit`, `canvas-delete`,
  `canvas-zoom-in`, `canvas-zoom-out`, `canvas-fit`;
  `canvas-text-dialog`, `canvas-link-dialog`, `canvas-label-dialog`, each with
  `-body`, `-input`, `-error`, `-save`, `-cancel`; `canvas-object-picker`
  (`-body`, `-cancel`), `canvas-object-search`, `canvas-object-option`
  (`data-uuid`); the mode button `floating-mode` (`data-mode`).
- Database: `database-viewer`, `database-table`, `database-grid-wrap`,
  `database-table-tab`, `table-class-tag`, `database-table-menu`,
  `database-column-menu`, `database-row-menu`, `database-add-table`,
  `database-add-column`, `database-add-row`, `database-cell-input`,
  `database-message`, `database-warnings`, `cell-chips`; cells carry the column
  name and the stored value (`data-column`, `data-value`), rows the row id;
  `ref-picker`, `-search`, `-option` (`data-value`), `-note`, `-extra`
  (`data-extra` = `create` or `add-file`); `multi-picker`, `multi-chip`,
  `multi-chip-remove`, `multi-add`, `multi-done`; `row-form-dialog`,
  `row-field` (`data-column`), `row-field-words`, `row-form-save`, `-cancel`,
  `-delete`, `-error`; `rename-table-…` and `rename-column-…` with `dialog`,
  `input`, `confirm`; `table-class`, `table-class-option`, `table-class-dialog`,
  `-confirm`, `-cancel`.
- Column dialog, prefix `add-column` or `retype-column`: `-dialog`, `-name`,
  `-type`, `-ref`, `-multiple`, `-unit`, `-option-value`, `-option-up`,
  `-option-down`, `-option-remove`, `-option-add`, `-option-iri`, `-meaning`,
  `-meaning-body`, `-property` (with `-filter`, `-option`, `-custom`),
  `-class`, `-unit-iri`, `-warnings`, `-confirm`, `-cancel`.
- Menu action ids: `row.edit`, `row.delete`, `table.rename`, `table.class`,
  `table.delete`, `column.rename`, `column.type`, `column.delete`,
  `new:canvas`, `new:database`.
- Ontology: `ontology-viewer`, `ontology-view-tree`, `ontology-view-schema`,
  `ontology-add-type`, `ontology-prefix`, `ontology-meta`,
  `ontology-description`, `ontology-warning`, `ontology-search`,
  `ontology-tree`, `ontology-class-row` (`data-iri`, `data-depth`),
  `ontology-twisty`, `ontology-usage-count`, `ontology-property-row`,
  `ontology-card` (`data-iri`), `ontology-card-title`, `-comment`, `-parents`,
  `-children`, `-properties`, `-pages`, `-no-pages`, `-pane`, `-back`, `-sheet`,
  `-close`; `ontology-copy-iri`; `ontology-schema` (`data-nodes`,
  `data-edges`, `data-selected`), `ontology-schema-scope`; `add-type-dialog`,
  `-name`, `-label`, `-comment`, `-parent`, `-confirm`, `-cancel`.
- Files: `image-viewer`, `image-viewer-img`, `image-size`, `image-fit`,
  `image-fullscreen`, `zoom-viewer`, `zoom-in`, `zoom-percent`, `pdf-viewer`,
  `pdf-page` (`data-page`, `data-rendered`), `pdf-page-count`, `pdf-zoom`.

### 3.2 `expected` texts

They come from `database::expected_value`; use that function. `number`: "a
number, such as 137 or -1.5e3"; `bool`: "true or false"; `date`: "a date as
YYYY-MM-DD"; `datetime`: "a date and time such as 2026-12-18T09:30 or
2026-12-18T09:30:00+01:00"; `duration`: "an ISO 8601 duration such as PT2H30M
or P1Y2M10D"; `url`: "an absolute URL such as https://example.org"; `email`:
"an email address such as name@example.org"; `enum`: "one of the column's
options"; `ref`: "a row of the referenced table"; `page`: "a page of the
vault"; `file`: "an attachment of the vault". The client says
`{column}: expected …`, core says `"{column}": expected …`.

### 3.3 Core errors that reach the person

- Tables: "a table needs a name"; `a table name has at most {n} characters`;
  `"x" cannot name a table: no / or \, no leading dot`; `there is already a
  table "x"`; `table "x" cannot be deleted: {t.c, …} points to it`.
- Columns: "a column needs a name"; `"id" is reserved for the row ids`; "a
  column name has no line breaks"; `table "t" already has a column "c"`; "a ref
  column needs the table it points to"; `column "c" keeps its type: …` (type
  changed) or `column "c" is not changed: …` (options, several values or
  target changed); `option "x" cannot be deleted: {n} cells use it`;
  `column "c" stays multiple: …`.
- Rows: `the row no longer exists in table "t"` (the viewer matches "no longer
  exists").
- Canvas: `the canvas changed since it was read: canvas {uuid} is at version …`;
  validation texts such as `edge "e": its fromNode "x" is not on the canvas`,
  prefixed `operations[{i}] ({name}): ` in an edit and
  `canvas {uuid}: canvas.json: ` in a read.
- Objects: "the title must not be empty".

### 3.4 Shared dialogs

- Rename: heading "Rename table" / "Rename column", field "Name" (placeholder
  "name", text selected), "name must not be empty", button "Rename" /
  "Renaming…", hints "↵ to rename", "esc to close"; unchanged text just closes.
  Core's refusal is shown in the dialog.
- Confirm: title, text, "Cancel" and the red action. **Cancel is chosen at
  first**: Enter cancels, an arrow key then Enter confirms.
- Menus: arrows or `j`/`k` move, Escape closes, disabled entries are skipped.

## 4. E2e scenarios to carry over

Today the suite reads and changes vault data through
`__TAURI_INTERNALS__.invoke`. Natively the test process should do that with
`cerbo_core` on the vault folder (or the `cerbo` CLI): same checks, and an
"agent" edit really comes from outside. Fixtures to port: `e2e/fixtures/`
`canvas.ts`, `database.ts`, `database-column-semantics.ts`, `ontology.ts`,
`attachments.ts`.

Canvas, `e2e/specs/vault/canvas-viewer.e2e.ts`:

1. Four cards, the group "Plan" in its colour, both edges with labels (one ends at a group), bold text rendered, note excerpt, missing object said, everything inside the board.
2. Opens in preview without the add buttons; zoom buttons work; a double click edits nothing.
3. A text card and an object card added from the toolbar are saved, both centred in the view; group, colour and edges kept.
4. A card is moved by dragging (x unchanged); two cards are connected bottom to top, sides stored.
5. After an app restart the saved cards and edges show again.
6. A selected card is deleted with its edges.
7. A link card: "not an address" refused, "example.org" stored as "https://example.org".
8. An edge label is edited to "schema:about".
9. An agent's change shows by itself.
10. The same edit made again after an outside change is saved.
11. A save against a newer canvas shows the message, the agent's text wins, the refused card is gone.
12. A group moves with its cards; a card outside stays.
13. An object opens from its card.
14. Back to a page and Forward to the canvas.
15. Ctrl+wheel over a card zooms the board, not the interface.
16. New canvas from the New menu: title selected, renamed to "Map", empty hint, row in the tree.
17. Narrow: toolbar fully on screen, the board fills the rest.
18. Narrow: text, link, label and object dialogs keep their buttons reachable when taller than the window (4 tests).
19. Narrow: a text card is added, the toolbar stays; Back goes to the canvas opened before.

Database, `e2e/specs/vault/database-viewer.e2e.ts`:

20. Opens from a `cerbo:` link: tabs books and authors, id column hidden, row and page cells by name, window title "Library".
21. Switches tables.
22. The right panel shows Links (backlink "Reading", no similar notes), Agent, History, and the viewer stays.
23. The same tabs in the narrow sheet.
24. A page cell opens its page and the editor returns.
25. Found by search and opened, wide and narrow.

Database editing, `e2e/specs/vault/database-viewer-editing.e2e.ts`:

26. An edited cell is in the table file, row ids kept.
27. "many" in a number cell is refused, the editor stays, Escape restores 137.
28. Arrow keys move, typing starts editing, Tab saves and moves.
29. A ref cell is cleared and set again.
30. Add row edits at once and gets a UUIDv7 id; delete asks first.
31. A column of each simple type; a wrong date refused; a yes/no cell toggles.
32. A column is added, a type change refused ("keeps its type"), renamed, deleted.
33. A table is added, renamed; a table others point to cannot be deleted; deleted.
34. New database from the New menu with the title selected, table "Table", column "Name".
35. Narrow: the grid scrolls to its end; Add row uses the form, a wrong number saves nothing; a tap opens the row, Delete works; menus and the column dialog reachable.

Column semantics, `e2e/specs/vault/database-column-semantics.e2e.ts`:

36. Every new type is shown in its form; a page of another class is marked.
37. The class of the table shows on its tab.
38. A URL is handed to the browser (use a stand-in opener).
39. "137 EUR" is stored as 137.
40. A column of each new type with options, unit and meaning.
41. A file is added to a file cell (stand-in file dialog) and shows its name.
42. A text column becomes a choice with its distinct values.
43. Several values removed and added; one choice picked.
44. An option renamed, cells rewritten; a used option not deleted ("2 cells"); "stays multiple".
45. An unknown prefix is kept, reported under the grid and in the dialog.
46. The Meaning section shows the stored property and class.
47. The page picker lists only the class; "Create «Brand new GPU» as hw:GPU" adds it.
48. The class of the table is changed and changed back.
49. Narrow: choice, several values and duration in the row form ("soon" refused, "3:15" = "3 h 15 min"); row form, class dialog and column dialog with Meaning reachable.

Ontology, `e2e/specs/vault/ontology-viewer.e2e.ts`:

50. An imported ontology of the old shape opens parsed, without Add type; the card shows the parent.
51. The tree of "Kitchen" with an external parent as a group; usage count 1 on `my:Soup`.
52. Search "sou" keeps the ancestor; clearing restores the tree.
53. The card shows comment, subclass and property; "Pie" uses Soup; a parent link moves the selection.
54. The schema has 5 nodes and 3 edges, keeps the selection, a click on a node selects it.
55. "Stew" is added under Dish and selected.
56. Right panel tabs; a page opened from the card brings the editor back.
57. Narrow: switch and Add type on screen; card full size with Back; Add type dialog reachable; schema card in a sheet.

Files, `e2e/specs/vault/attachment-viewers.e2e.ts`:

58. The window title names the page, then the opened file.
59. An image shows "1 × 1" and the external open button.
60. Fullscreen starts at 100%, zoom in gives 125%, Escape closes.
61. A PDF shows "2 pages" and draws page 1; zoom in gives 125% width.
62. Shift+J / Shift+K step onto attachments and back.

Not covered today and worth adding natively: resize a card, save on leaving
within 500 ms, Delete and Backspace keys, a table without ids, a row deleted
elsewhere, a vocabulary above 150 classes, a broken image and PDF.

## 5. Hard parts in GTK 4

Read from the code and GTK's documented behaviour; nothing here was
prototyped. Libraries named are those already listed in `gtk4-deps` of
`nix/deps.nix` in this worktree (gtk4, libadwaita, gtksourceview5,
webkitgtk_6_0, poppler, graphene, at-spi2-core) unless said otherwise.

1. **Canvas board.** GTK has no node editor. Write one `gtk::Widget` subclass
   (`CanvasBoard`) holding offset and zoom. Cards are real child widgets
   (labels, buttons, focus and accessibility come free), placed in
   `size_allocate` with a `gsk::Transform` (translate, then scale); GTK maps
   pointer events through the transform. Dots, edges and arrows are drawn in
   `snapshot` with `gsk::Path` (GTK 4.14 or newer; else a cairo node). Find the
   edge under the pointer with `gsk::PathMeasure::closest_point` within about
   8 screen pixels. Edge labels are child widgets too. Allocate and map only
   children that meet the visible rectangle. Keep the model (cards, edges,
   selection, base, operations) in a module without GTK.
2. **Gestures that compete.** Board drag pans, card drag moves, handle drag
   connects, corner drag resizes, double click edits, link click opens. Use one
   `GestureDrag` on the board, decide by hit test at `drag-begin` (handle, then
   resize corner, then card, then board) and claim the sequence after about
   4 px, so buttons still get clicks. `EventControllerScroll` in the capture
   phase: with Ctrl zoom and stop, else pan. `GestureZoom` for the pinch. The
   app's own Ctrl+wheel interface zoom must skip events the board handled.
3. **Markdown in text cards.** A WebView per card is too heavy and would not
   take part in the board's transform. Render a subset (paragraphs, headings,
   lists, emphasis, code, links, images as text) to `gtk::Label` with Pango
   markup, one per block, with `activate-link` for `cerbo:` and web links. Use
   the same renderer as agent replies if that area writes a native one.
4. **Database grid.** `gtk::ColumnView` selects rows, not cells, and in-cell
   popovers and Tab handling fight its focus. Recommended: a custom grid
   widget with fixed row height, own cell cursor and keys (a plain port of
   `grid.ts`), one editor widget placed over the edited cell, only visible
   rows built, headers kept in view. ColumnView with a cell cursor kept beside
   it is the cheaper fallback if thousands of rows are not a goal.
5. **Saving on blur.** Opening a popover or file dialog takes focus from the
   cell. Do not save on every focus loss: save when focus moves to another
   widget of the same window outside the editor and its popovers, and keep the
   edit open while a picker or dialog belongs to it. A refused value must keep
   the editor and its text.
6. **Pickers.** One widget for row, page, choice, file and term pickers:
   `gtk::Popover` with `SearchEntry` and a `ListView` over a filtered list
   model. "None", "Create …", "Add a file…" and "Use …" are rows of the same
   list, so arrows and Enter reach them.
7. **Date and time.** GTK has no such field: an entry with
   `YYYY-MM-DD HH:MM` plus a popover with `gtk::Calendar` and two
   `SpinButton`s. Use `chrono::Local` for the offset at the chosen date.
8. **Ontology schema.** Replace Cytoscape with an own layered layout: level =
   breadth-first distance from the nodes without a superclass edge, levels as
   rows, nodes ordered by the mean position of their neighbours above, node
   width from the measured text (today `max(48, 7*chars + 20)` × 28). Draw in
   `snapshot`, sharing pan, zoom and path code with the canvas. The picture
   need not match Cytoscape's; tests check counts and selection. "Show all"
   on Schema.org means about a thousand nodes: draw only what is visible and
   lay out off the main thread. Give nodes an accessible name and position for
   the e2e driver.
9. **PDF.** Poppler through its GLib API (`poppler-rs`): render each page to a
   cairo surface at `scale * scale_factor` on a worker, show it as a
   `gdk::MemoryTexture` in a vertical list, build pages within 600 px of the
   view and drop far ones. A Poppler document is not thread safe: keep it on
   one worker thread. Check that the crate version matches the chosen gtk-rs
   release; pdfium is the alternative but is not in the Nix inputs.
10. **Images.** `gtk::Picture` with `ContentFit::ScaleDown` for the fitted
    view. `gdk::Texture` itself reads PNG, JPEG and TIFF; GIF, WebP, AVIF, BMP
    and ICO need gdk-pixbuf loaders or glycin (not in the inputs yet), SVG
    needs librsvg. An animated GIF shows only its first frame unless its
    frames are played.
11. **Outside changes.** The 2 s poll is simple and correct; keep it first
    (stop it while the window is hidden). Since the watcher already sees
    `vault/<uuid>/`, a "this object's files changed" message can replace it.
12. **Saving at quit.** `flush` is asynchronous. The window's `close-request`
    must return `Propagation::Stop`, wait for the open viewer's flush and then
    close; the same for a vault switch.
13. **E2e access.** Custom-drawn edges and schema nodes do not appear in
    AT-SPI. Expose them as accessible children, or give the driver a
    debug-only state query (counts, rectangles, selection), which replaces
    today's `data-*` attributes.

## 6. Where spec and code differ

Follow the code unless the change's delta specs decide otherwise.

- `canvas-editor` never mentions that editing needs the app's write mode. In
  preview the toolbar's add, edit and delete parts are hidden and cards do not
  move; e2e tests check it.
- `canvas-editor` names only Delete; Backspace deletes too.
- `database/viewer.ts` calls the viewer read only. It edits, and always:
  databases have no write/preview toggle.
- `database-editing` describes the row form as a phone feature; "Edit row"
  opens it in wide windows as well.
- `ontology-management`, "Vault-owned ontologies", still names
  `.cerbo/ontology-map.json` and `meta.ttl`; the code and the other
  requirements use the `prefixes` table of `cerbo.toml` and `ontology.ttl`.
- `object-viewers`, "Viewer plugin contract", prescribes a folder glob and a
  lazy import; natively the registry is static.
- Core says "{n} cells use it" and "{n} cells do not fit" also for one cell.
- `ontology_read` and `ontology_add_type` use only the vault, not the
  temporary store, so a temporary ontology would not open.
