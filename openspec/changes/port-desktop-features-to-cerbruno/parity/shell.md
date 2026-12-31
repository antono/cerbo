# Parity: shell (window, navigation, search, panels)

What the current desktop app (Svelte + Tauri) does in this area and what `cerbruno` has to do to match it. Desktop Linux only.

**How to read it.** One entry per requirement. Scope is **UI** (cerbruno must build it), **SHARED** (core or cerboid already does it; cerbruno only must not break it) or **OUT** (with the reason). "Delta" names an active change whose text adds to or replaces the main spec. Paths are relative to the repository root; `stores` is `src/lib/stores.svelte.ts`, `layout.svelte` is `src/routes/+layout.svelte`, `e2e/` cases are under `e2e/specs/`. Line numbers are as of 2026-12-30.

**What cerbruno has now** (`cerbruno/src/app.rs`, `worker.rs`, `vault.rs`, `preview.rs`): a fixed 280px sidebar with the page tree, a live-preview editor with autosave and an outside-change notice, `--vault --page --snap`, and light/dark taken from the system. Nothing else in this file exists there yet.

**Counts.** 177 entries: 124 UI, 33 SHARED, 20 OUT.

## Decisions to take first

1. **No preview mode.** The old app has Edit and Preview; cerbruno has one live-preview editor. Many keys are scoped to "preview, no input focused" (`r`, `m`, `Del`, `j`, `k`, `J`, `K`, `i`). Proposed reading: they act when no text field has focus (`Tx::text_focused()` is false), `Esc` in the editor leaves it, `i` or a click enters it. `Ctrl+E` and the floating mode button then either toggle focus or a read-only state. This needs a delta spec, not a silent choice.
2. **Who owns the index.** The old app opens the index in its own process. cerbruno may do the same with core (as below) or ask cerboid (`Call::Backlinks`, `OutgoingLinks`, `Similar`, `SearchHybrid`, `Sparql`, `core/src/rpc/mod.rs:1004-1052`). cerboid takes the same index lock, so the "another Cerbo process is using the index" states stay either way.
3. **Superseded spec text.** `unify-window-toolbar` still says the toolbar shows the page path, a search field and mode toggle. The main spec `desktop-window-toolbar` and the code are newer: window title only, search icon, floating toggle. Build the main spec.

## 1. App shell: one action registry, one key router

Common facts for this section. Every command is one record in `src/lib/actions.ts:205-590`: id, label (may depend on state), icon, synonyms, hotkey, `when`, `run`. Toolbar tooltips, menus, command mode, key dispatch and the help window all read it. Nothing in it exists in Rust: port the table (790 lines) first, everything below hangs on it.

| Hotkey | Action | Notes |
|---|---|---|
| `Ctrl+P` / `Ctrl+Shift+P` | Search pages / Show all commands | the second also works over dialogs and closes search when it is open |
| `Ctrl+N` | New note | over dialogs |
| `Ctrl+O` / `Ctrl+Shift+O` | Switch vault / Add vault | |
| `Ctrl+E` | Switch to preview / Switch to edit | needs an open object |
| `Ctrl+\` / `Ctrl+Shift+\` | Page tree / Right panel | by physical key |
| `Ctrl+Alt+1..5` | Show Attachments, Links, Outline, Agent, History | by physical key |
| `Ctrl+T` | Dark theme / Light theme | over dialogs |
| `Ctrl+Shift+=`, `-`, `0` | Zoom in, out, reset | over dialogs, by physical key |
| `Ctrl+Shift+E` | SPARQL console | over dialogs |
| `F1` | Keyboard shortcuts | over dialogs |
| `Ctrl+Q` | Quit | |
| `Alt+Left` / `Alt+Right` | Go back / Go forward | not while a text field has focus |
| `Shift+J` / `Shift+K` | Next page / Previous page | preview scope |
| `r`, `m`, `Del` or `Backspace` | Rename, Move, Delete note | preview scope |

### shell-01 `command-palette`: Every action is listed [UI]

- Person: `>` lists every available action with icon, label and hotkey on the right. Unavailable ones are left out (no page: no Rename, Move, Delete; no vault: no New, no Clear search history; not git-backed: no Commit or Sync). Labels follow state: "Hide page tree"/"Show page tree", "Dark theme"/"Light theme". "Show all commands" is not in its own list.
- Backend: `src/lib/actions.ts:205` (table), `:652` `actionAvailable`, `:658` `availableActions`. TypeScript only.
- Tests: `vault/command-palette.e2e.ts` "opens with > typed and closes on a second Ctrl+Shift+P"; `vault/page-navigation.e2e.ts` "offers Go back and Go forward in command mode only when they apply"; unit `src/lib/actions.test.ts`.

### shell-02 `global-hotkeys`: Non-confirmation shortcuts preserved [UI]

- Person: with no dialog, every hotkey in the table works, also while typing. With an ordinary dialog open only the ones marked "over dialogs" work. Modifiers must match exactly. A matched but unavailable action still eats the key. On a non-Latin layout letter hotkeys fall back to the physical key, so `Ctrl+P` works on a Cyrillic layout.
- Backend: `src/lib/actions.ts:714` `matchesHotkey`, `:736` `pressedKey`, `:755` `actionForKey`, `:778` `dispatchHotkey`; caller `layout.svelte:245-271`. In Rune: `App::on_key_capture`, `Tx::physical_key`, `Tx::text_focused`.
- Tests: unit `src/lib/actions.test.ts`, `hotkeys.test.ts`; e2e indirectly in every hotkey case.

### shell-03 `global-hotkeys`: Confirmation modal hotkey suppression [UI]

- Person: while a confirmation shows (quit, delete note, remove vault, delete view, discard temporary) no app hotkey runs, not even `F1` or `Ctrl+T`.
- Backend: `src/lib/hotkeys.ts:24` `confirmationOpen`.
- Tests: unit `src/lib/hotkeys.test.ts`. No e2e case presses a hotkey over a confirmation: add one.

### shell-04 `global-hotkeys`: Confirmation modal active-state gating [UI]

- Person: the same block also covers the migration, "data not fetched" and "rename vault folder" dialogs.
- Backend: `layout.svelte:245`.
- Tests: as above.

### shell-05 `keyboard-shortcuts`: Escape to Close [UI]

- Person: `Esc` closes the innermost thing: menu, then dialog, then drawer or floating panel. Focus goes back to where it was. In a confirmation it means Cancel.
- Backend: `src/lib/hotkeys.ts:76` `anyDialogOpen`, `stores:419` `closeAllDialogs`, `layout.svelte:139`.
- Tests: `vault/sparql-console.e2e.ts` "closes with Escape"; `vault/keyboard-help.e2e.ts` "closes with Escape"; `vault/responsive-layout.e2e.ts` "closes an overlay with Esc, its toggle and an outside click". Focus return is not tested.

### shell-06 `application-lifecycle`: Mutual Exclusivity of Actions [UI]

- Person: only one dialog, search window or switcher at a time. Starting another closes the first, then opens the new one.
- Backend: `stores:419` `closeAllDialogs`, `stores:582` `openSearch`. Best kept as one enum field in cerbruno's state instead of the old app's many booleans (`src/lib/hotkeys.ts:41` lists them).
- Tests: none direct; covered by `vault/command-palette.e2e.ts` "runs New folder from >folder + Enter with focus in the dialog".

### shell-07 `keyboard-shortcuts`: Global Page Search Shortcut [UI]

- Person: `Ctrl+P` opens the search window with an empty, focused field, from anywhere except over a dialog that is open.
- Backend: action `search.pages`, `src/lib/actions.ts:208`.
- Tests: `vault/page-search.e2e.ts` "opens empty with every page listed and the page hint in the footer".

### shell-08 `keyboard-shortcuts`: Command mode shortcut [UI]

- Delta `unify-window-toolbar`. Person: `Ctrl+Shift+P` opens search with `>` typed; pressed again while search is open, it closes it.
- Backend: action `search.commands`, `src/lib/actions.ts:217`.
- Tests: `vault/command-palette.e2e.ts` "opens with > typed and closes on a second Ctrl+Shift+P".

### shell-09 `keyboard-shortcuts`: Create Page Shortcut [UI]

- Person: `Ctrl+N` closes any dialog, creates "Untitled" at once (no form), opens it for writing with the title selected.
- Backend: `core/src/page.rs:17` `page_create`; naming and title selection in `stores:1978` `newPage` (editor area owns the rest).
- Tests: `vault/object-creation.e2e.ts` "keeps Ctrl+N making a page and nothing else".

### shell-10 `keyboard-shortcuts`: Vault Selector Shortcut [UI]

- Person: `Ctrl+O` opens the "Switch Vault" window (vault area draws it).
- Backend: action `vault.switch`, `src/lib/actions.ts:237`; `core/src/vault.rs:366` `vault_list`.
- Tests: `vault/vault-open.e2e.ts` "shows the vault path in the selector".

### shell-11 `global-hotkeys`: Vault Selector Shortcut Registration [UI]

- Same behaviour as the entry above; one implementation serves both.
- Tests: as above.

### shell-12 `keyboard-shortcuts`: Add Vault Shortcut [UI]

- Person: `Ctrl+Shift+O` opens the system folder picker at the home folder; the picked folder is registered under its folder name and opened. Cancel does nothing.
- Backend: `stores:1052` `quickAddVault`, `stores:1039` `addVault`; picker in Rune: feature `native-file-dialog`.
- Tests: none (WebDriver cannot drive the system picker); cerbruno needs a seam to inject the picked path.

### shell-13 `global-hotkeys`: Add Vault Shortcut Registration [UI]

- Same behaviour as the entry above.
- Tests: none.

### shell-14 `keyboard-shortcuts`: Page tree toggle shortcut [UI]

- Delta `unify-window-toolbar`. Person: `Ctrl+\` hides or shows the page tree, also while typing. In a wide or medium window the choice is saved.
- Backend: `stores:498` `toggleLeftSidebar`, `src/lib/layout.ts:56` `togglePanel`; field `left_sidebar_visible`, `core/src/ui_settings.rs:19`.
- Tests: `vault/window-toolbar.e2e.ts` "toggles both panels and shows them pressed".

### shell-15 `keyboard-shortcuts`: Right panel toggle shortcut [UI]

- Delta `unify-window-toolbar`. Person: `Ctrl+Shift+\` hides or shows the right panel. Saved only in the wide layout.
- Backend: `stores:506` `toggleRightSidebar`; field `right_sidebar_visible`.
- Tests: as above.

### shell-16 `keyboard-shortcuts`: Edit and preview shortcut [UI]

- Delta `unify-window-toolbar`. Person: `Ctrl+E` switches the open object between edit and preview and keeps the caret and scroll place. See decision 1.
- Backend: `stores:575` `toggleEditorMode`.
- Tests: `vault/page-navigation.e2e.ts` "toggles edit and preview with Ctrl+E".

### shell-17 `keyboard-shortcuts`: Interface Zoom Shortcuts [UI]

- Person: `Ctrl+Shift+=` and `Ctrl+Shift+-` step the whole interface through 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200%; `Ctrl+Shift+0` resets. At an end nothing more happens. Kept across restarts; a broken saved value means 100%.
- Backend: `src/lib/zoom.ts:22-55` (port, 55 lines); field `zoom`, `core/src/ui_settings.rs:46`. Rune: `Cx::zoom`; the titlebar height must follow (`Cx::titlebar_height`).
- Tests: `vault/interface-zoom.e2e.ts` both cases; unit `src/lib/zoom.test.ts`.

### shell-18 `keyboard-shortcuts`: Theme Toggle Shortcut [UI]

- Person: `Ctrl+T` flips light and dark at once, also over ordinary dialogs, and saves the choice.
- Backend: action `theme.toggle`, `src/lib/actions.ts:485`.
- Tests: `vault/window-toolbar.e2e.ts` "names the target theme in the ⋯ menu and flips it".

### shell-19 `keyboard-shortcuts`: SPARQL Console Shortcut [UI]

- Person: `Ctrl+Shift+E` opens the console, and closes it when open. Blocked only by confirmations.
- Backend: action `sparql.console`, `src/lib/actions.ts:526`.
- Tests: `vault/sparql-console.e2e.ts` "closes with Ctrl+Shift+E and keeps the last query run for the next open".

### shell-20 `keyboard-shortcuts`: Shortcuts Help Shortcut [UI]

- Person: `F1` opens the help window and closes it when open.
- Backend: action `help.shortcuts`, `src/lib/actions.ts:564`.
- Tests: `vault/keyboard-help.e2e.ts` "opens with F1 and lists the five groups", "toggles with F1".

### shell-21 `keyboard-shortcuts`: Go Back Shortcut [UI]

- Person: `Alt+Left` opens the previous history step. In a text field it keeps its editing meaning and does not navigate.
- Backend: `stores:2338` `goToStep`; see section 4.
- Tests: `vault/page-navigation.e2e.ts` "goes back and forward through the opened pages with Alt+← and Alt+→".

### shell-22 `keyboard-shortcuts`: Go Forward Shortcut [UI]

- Person: `Alt+Right`, the mirror of the entry above.
- Tests: as above, and "drops the forward history when another page opens".

### shell-23 `keyboard-shortcuts`: Preview Mode Page Operations [UI]

- Person: with no text field focused, `r` opens Rename, `m` Move, `Del` or `Backspace` the delete confirmation for the open object; `j`/`k` or arrows scroll by 100px; `J`/`K` step through the tree.
- Backend: `src/lib/actions.ts:410-449`; scroll in `layout.svelte:245-271`; stepping in `stores:1595-1620`.
- Tests: `vault/page-navigation.e2e.ts` for `J`/`K`; `editor/page-preview.e2e.ts` "scrolls with j and k". The keys `r`, `m` and `Del` have no e2e case (rename and delete are only tested from ⋯).

### shell-24 `preview-scroll-hotkeys`: Sidebar Next Page [UI]

- Neighbour spec, included because the keys live in this registry. Person: `J` opens the next visible tree row that Cerbo opens itself (note, memory, canvas, database, ontology, image, PDF), wrapping to the first. Folders, collapsed content, missing objects and outside-app attachments are skipped. Starts from the open object. Not while typing.
- Backend: `stores:1595` `stepOrder`, `:1606` `openNextPage`; needs the tree's visible row order.
- Tests: `vault/page-navigation.e2e.ts` "opens the next and previous page in sidebar order with Shift+J and Shift+K, wrapping around", "does not switch pages with Shift+J while typing in the editor".

### shell-25 `preview-scroll-hotkeys`: Sidebar Previous Page [UI]

- Person: `K`, the mirror; with nothing open it goes to the last row.
- Backend: `stores:1613` `openPrevPage`.
- Tests: as above.

### shell-26 `preview-scroll-hotkeys`: Preview Scroll Down [UI]

- Person: `j` or `Down` scrolls the page 100px, smoothly. On a focused tree row it moves the row focus instead. In a text field it types.
- Backend: `layout.svelte:245-271`.
- Tests: `editor/page-preview.e2e.ts` "scrolls with j and k". The tree row case is the sidebar area's.

### shell-27 `preview-scroll-hotkeys`: Preview Scroll Up [UI]

- Person: `k` or `Up`, the mirror.
- Tests: as above.

### shell-28 `keyboard-shortcuts`: Sidebar Navigation Shortcuts [UI]

- Person: this requirement is about the help window: the groups "Navigation", "Sidebar tree", "Preview mode" and "Write mode" list the tree and mode keys. The keys themselves belong to the sidebar area.
- Backend: `src/lib/KeyboardHelp.svelte`, `src/lib/actions.ts:635` `HELP_NAVIGATION`.
- Tests: `vault/keyboard-help.e2e.ts` "opens with F1 and lists the five groups".

### shell-29 `keyboard-shortcuts`: Existing Shortcuts Preserved [UI]

- Person: the help also lists page search, new page, theme, help and quit.
- Backend: `src/lib/actions.ts:615` `HELP_ACTIONS`.
- Tests: `vault/keyboard-help.e2e.ts` "shows the registry hotkeys of app actions and navigation".

### shell-30 `keyboard-shortcuts`: Cross-Platform Key Mapping [OUT]

- `Cmd` on macOS. cerbruno targets Linux. Keep the modifier in one place (`mod`) so it can be added.

## 2. Window and toolbar

Common facts. The toolbar is 43px high on the sidebar background with a bottom border; buttons 28px, icons 16px. Tooltip is `label (hotkey)`. Code: `src/lib/WindowToolbar.svelte`, `src/lib/toolbar.ts`. Rune: `App::titlebar(Titlebar::new(43.0).own_frame(true).controls(false))`. Without `own_frame(true)` X11, KDE, Sway, Hyprland and niri keep their native title bar.

### shell-31 `desktop-window-toolbar`: Toolbar control order [UI]

- Person, wide and medium, left to right: vault button (Cerbo icon, name up to 14rem then ellipsis, chevron; "Add vault" when there is none), page tree toggle, New, Back, Forward, empty drag area, Search, git status, vault history, trash, right panel toggle, ⋯, a separator, close. Every control has an accessible name: "Switch vault: <name>", "Page tree", "New…", "Go back", "Go forward", "Search pages", "Right panel", "More actions", "Quit Cerbo". Back and Forward are dimmed (0.4) when there is no step.
- Not in the spec: the vault history and trash buttons (git-backed and any vault respectively); they belong to the git and trash areas but need these slots.
- Backend: `src/lib/WindowToolbar.svelte`.
- Tests: `vault/window-toolbar.e2e.ts` "gives every control an accessible name", "shows no page path or title, and keeps the controls in order".

### shell-32 `desktop-window-toolbar`: One toolbar at the top of the window [UI]

- Delta `unify-window-toolbar`. Person: one bar across the full width, above tree, editor and panels; no second header in the sidebar or editor.
- Tests: `vault/window-toolbar.e2e.ts` as above.

### shell-33 `desktop-window-chrome`: App-drawn title bar [UI]

- Person: the bar shows the vault name, never the page. The system window title is "<page> — <vault>", the one that exists alone, or "Cerbo". An object in a viewer counts as the page. Dragging empty space moves the window; a double click maximizes or restores; controls never start a drag.
- Backend: `src/lib/toolbar.ts:59` `windowTitle` (port). Rune: `Tx::set_title`, `El::window_drag`, `El::no_window_drag`.
- Tests: most e2e cases read the window title through `document.title`; dragging is untested. cerbruno tests need another way to read the open page.

### shell-34 `desktop-window-toolbar`: Toolbar drags the window [UI]

- Delta. Same behaviour as above.
- Tests: none (WebDriver cannot move a window).

### shell-35 `desktop-window-chrome`: Window opens without a native frame [UI]

- Person: no system title bar and no system buttons, on any compositor. Default size 800x600 (`src-tauri/tauri.conf.json`; cerbruno now uses 1100x760).
- Tests: none.

### shell-36 `desktop-window-chrome`: Close button inside the app [UI]

- Person: X at the right end, 44px wide, tooltip "Quit Cerbo (Ctrl+Q)", red `#ef4444` with a white icon on hover, reachable with Tab, starts the quit confirmation. No minimize or maximize buttons.
- Backend: `src/lib/window-chrome.ts:40` `requestQuit`.
- Tests: `vault/window-toolbar.e2e.ts` "asks before quitting from the ⋯ menu and from the close button".

### shell-37 `desktop-window-chrome`: Window stays resizable without a frame [UI]

- Person: all edges and corners resize with the matching cursor; nothing when maximized.
- Backend: the old app relies on Tauri for this. Rune draws interior resize bands with `own_frame(true)`.
- Tests: none.

### shell-38 `desktop-window-chrome`: Window corners and shadow [UI]

- Person: rounded corners (10px) while restored, square when maximized or fullscreen, no app-drawn outline.
- Gap: with its own frame Rune rounds at 10pt but also draws a 1pt hairline border (`Titlebar` docs). That breaks "no outline"; either accept it in a delta spec or find an option.
- Tests: none.

### shell-39 `desktop-window-toolbar`: Overflow menu [UI]

- Person: ⋯ opens a menu. First, only with a page open: Rename note `r`, Move note `m`, Copy link, Reveal in tree, Delete note `Del` (red). Then: Show all commands, Dark theme/Light theme, Zoom in (N%), Zoom out (N%), Reset zoom (100%), SPARQL console, New folder, Vault info, Git credentials, Keyboard shortcuts, About Cerbo, Quit. Hotkeys on the right. The order is the code's; the delta spec orders it differently.
- Backend: `src/lib/actions.ts:594` `PAGE_MENU`, `:597` `OVERFLOW_MENU`; Copy link writes the Markdown link `[title](cerbo:///<uuid>)`, `src/lib/action-host.ts:171`; Reveal is `stores:1838`.
- Tests: `vault/window-toolbar.e2e.ts` "renames the page from the ⋯ menu, whose page entries come first"; `vault/interface-zoom.e2e.ts` "zooms from the ⋯ menu".

### shell-40 `desktop-window-toolbar`: Page path and page menu [UI]

- Person: no path or title in the toolbar; page actions live at the top of ⋯. (The delta's clickable path is superseded.)
- Tests: as above.

### shell-41 `desktop-window-toolbar`: Save state in the toolbar [UI]

- Person: while an edit is not yet on disk, ⋯ carries a 6px primary-colour dot and its tooltip becomes "More actions (unsaved changes)". It goes away after the save. Nothing says "Saved".
- Backend: cerbruno has the state already: `Page::is_edited`, `cerbruno/src/app.rs:278`.
- Tests: `vault/window-toolbar.e2e.ts` "shows the save dot while an edit is unsaved".

### shell-42 `desktop-window-toolbar`: Search field [UI]

- Person: an icon button that opens search with an empty field.
- Spec not met: the main spec wants the tooltip "Search pages or > command"; the app shows "Search pages (Ctrl+P)".
- Tests: `vault/window-toolbar.e2e.ts` "search is an icon button".

### shell-43 `desktop-window-toolbar`: Panel toggles [UI]

- Delta. Person: "Page tree" and "Right panel" buttons, drawn and announced as pressed while their panel shows. With nothing saved both are shown.
- Backend: `stores:490` `isPanelShown`, `src/lib/layout.ts:45` `panelShown`.
- Tests: `vault/window-toolbar.e2e.ts` "toggles both panels and shows them pressed"; unit `src/lib/layout.test.ts`.

### shell-44 `desktop-window-toolbar`: Vault menu [UI]

- Delta. Person: the vault button opens the vault selector; with no vault it reads "Add vault" and opens the folder picker.
- Tests: `vault/vault-open.e2e.ts`; `empty/empty-state.e2e.ts` "shows the add-vault prompt".

### shell-45 `vault-selector`: Replace old switcher [UI]

- Delta `unify-window-toolbar`; the rest of that spec is the vault area's. Person: the sidebar shows no vault name or vault list.
- Tests: `vault/vault-open.e2e.ts`.

### shell-46 `desktop-window-toolbar`: Edit and preview toggle [UI]

- Delta, position superseded: a round 44px button floats at the bottom right of the editor, not in the toolbar. Eye icon "Switch to preview (Ctrl+E)" or pencil "Switch to edit (Ctrl+E)". See decision 1.
- Tests: `vault/window-toolbar.e2e.ts` "floats the edit/preview toggle at the bottom right of the editor, not in the toolbar".

### shell-47 `desktop-window-toolbar`: Toolbar menus work from the keyboard [UI]

- Delta. Person: Enter or Space opens a menu with its first entry focused; arrows or `j`/`k` move and wrap, skipping disabled entries; Enter runs; `Esc` closes and returns focus. Also closes on an outside press, window blur or resize. Pressing the button within 300 ms of its menu closing does not reopen it. The menu is at least 11rem wide and stays 4px inside the window.
- Backend: `src/lib/RowMenu.svelte`, `src/lib/toolbar.ts:27` `shouldOpenMenu`. Rune kit: `overlays/menu`.
- Tests: unit `src/lib/toolbar.test.ts`.

### shell-48 `desktop-responsive-layout`: Wide layout [UI]

- Delta. Person: at 1000px and wider tree, editor and right panel stand side by side. Defaults: tree 260px, right panel 280px. Dragging a border resizes (9px target, 2px primary line on hover). Tree 200 to 600px; right panel from 250px to the larger of 600px and half the window.
- Backend: `src/lib/layout.ts:83-117` (port). The tree width is saved when the drag ends (`sidebar_width`); the right panel width is never saved.
- Tests: `vault/responsive-layout.e2e.ts` "docks the remembered panels again"; unit `src/lib/layout.test.ts`.

### shell-49 `desktop-responsive-layout`: Editor keeps its width [UI]

- Delta. Person: the editor is never narrower than 360px; the right panel gives way first, then the tree.
- Backend: `src/lib/layout.ts:109` `dockedWidths`.
- Tests: unit `src/lib/layout.test.ts`.

### shell-50 `desktop-responsive-layout`: Width classes [UI]

- Delta. Person: wide from 1000px, medium 700 to 999px, narrow below 700px, switching live while resizing.
- Backend: `src/lib/layout.ts:22` `widthClassFor`. Measure in interface points after zoom, as the old app does.
- Tests: `vault/responsive-layout.e2e.ts` "medium (800px)" and "narrow (390px)" groups.

### shell-51 `desktop-responsive-layout`: Medium layout [UI]

- Delta. Person: the tree stays docked; the right panel floats over the editor from the right edge, 280px but at most the window minus 48px, without changing the editor's width. The path part of the text is superseded.
- Backend: `src/lib/layout.ts:39` `isDocked`.
- Tests: `vault/responsive-layout.e2e.ts` "docks no right panel; search is an icon and no path shows", "floats the right panel over the editor without changing its width".

### shell-52 `desktop-responsive-layout`: Narrow layout [UI]

- Delta. A desktop window can be this narrow (minimum 360px), so it is not only a phone case. Person: only the editor is docked. The tree is a drawer from the left with the vault button and New at its top; picking a page closes it. The right panel is a sheet from the bottom, 60% high over a dimmed backdrop, with the same tab strip (the spec's "Backlinks, Similar and Files" tabs are superseded).
- Tests: `vault/responsive-layout.e2e.ts` "closes the drawer when a page is picked in it", "opens the right panel from ⋯ as a sheet with the icon tabs, closing the drawer".

### shell-53 `desktop-responsive-layout`: Narrow toolbar [UI]

- Delta. Person: ☰, Back, Search, git status, ⋯, close. ⋯ starts with Go forward and the right panel entry. The spec's page title is superseded.
- Backend: `src/lib/toolbar.ts:51` `overflowMenuIds`.
- Tests: `vault/responsive-layout.e2e.ts` "shows the page across the full width with a reduced toolbar".

### shell-54 `desktop-responsive-layout`: Overlays close predictably [UI]

- Delta. Person: drawer, floating panel and sheet close on `Esc`, on an outside click (which does nothing else) and on their own toggle. Opening one closes the other.
- Backend: `stores:538` `closeOverlay`, `src/lib/layout.ts:56-73`.
- Tests: `vault/responsive-layout.e2e.ts` "closes an overlay with Esc, its toggle and an outside click".

### shell-55 `desktop-responsive-layout`: Docked panel state is kept per width class [UI]

- Delta. Person: opening an overlay in a small window never changes what the wide window remembers.
- Backend: `src/lib/layout.ts:73` `changeWidthClass`, the `persist` flag of `:56`.
- Tests: `vault/responsive-layout.e2e.ts` "docks the remembered panels again".

### shell-56 `desktop-responsive-layout`: Minimum window size [UI]

- Delta. Person: the window stops at 360 by 480.
- Backend: Rune `WindowOptions` size limits or `Tx::set_window_size_limits`.
- Tests: none.

## 3. Search window

Common facts. One modal, 600px wide, 20% from the top. Field, mode buttons **Objects / Text / Commands**, list, footer hints. The first character sets the mode: none is Objects, `?` is Text, `>` is Commands. Placeholders: "Search pages, databases, files...", "Search the text of pages...", "Run a command...". Up and Down wrap; the selection returns to the first row when the text changes and is scrolled into view. A backdrop click closes. Code: `src/lib/GlobalSearch.svelte`, `command-mode.ts` (119 lines), `search-results.ts` (136), `text-search.ts` (128), `search-history.ts`.

### shell-57 `object-search`: Search finds every object type [UI]

- Delta `page-search-text-mode-and-history` (already merged in the main text). Person: at most 15 objects whose title contains the text, ignoring case, `ё` read as `е`. A hit that is not a page shows its type ("Database", "Image", "Agent memory", "View") and icon. The default view "All notes", objects that cannot be opened and temporary objects are left out.
- No hit: `Nothing found matching "x"` and a button `Create page "x"`. Enter then creates it. `Ctrl+Enter` always opens the object with exactly that title (ignoring case) or creates a page.
- Backend: `core/src/page.rs:222` `page_list`, `core/src/object.rs:822` `object_list`, `core/src/view.rs:316` `view_list`, `core/src/tree.rs:110` `is_default_view`. Filtering is TypeScript only: `src/lib/search-results.ts:42-136`.
- Tests: `vault/page-search.e2e.ts` "filters by title, case-insensitively", "shows the empty state with a Create button for no match, and the button creates the page", "creates a page with Ctrl+Enter, and opens the existing one for a title that exists"; `vault/page-search-history.e2e.ts` "finds ё by е".

### shell-58 `object-search`: Opening a hit [UI]

- Person: Enter or a click closes search and opens the object as a `cerbo:` link does: page or memory in the editor, database, canvas, ontology, image or PDF in its viewer, other attachments in the system's application, a view in the sidebar.
- Backend: `src/lib/cerbo-open.ts:28` `openTarget`, `stores:1518` `openCerboObject` (port both: every other list needs them).
- Tests: `vault/page-search.e2e.ts` "moves the selection with the arrow keys, wrapping around, and opens it on Enter", "opens a page on click".

### shell-59 `object-search`: Order of title hits [UI]

- Delta. Person: whole title, start of title, start of a word, anywhere; inside a tier by search history rank, then pages first, then title.
- Backend: `src/lib/search-results.ts:54` `matchTier`, `:106` `searchHits`. Port; good candidate for core.
- Tests: `vault/page-search-history.e2e.ts` "lists the start of a title before a match inside it"; unit `src/lib/search-results.test.ts`.

### shell-60 `object-search`: Empty search box lists the search history first [UI]

- Delta. Person: with nothing typed, objects of the history come first by rank with the first one selected, then pages in vault order, then other objects by title.
- Tests: `vault/page-search-history.e2e.ts` "opens the box on the pages opened from search, most often first, selected".

### shell-61 `object-search`: Text mode searches the pages' text [UI]

- Delta. Person: up to 20 pages, best first. Each row shows the title, the section it was found in, and up to two lines of snippet with the query words (two letters or more) in bold. A note line appears when only words were searched. No hit: `No page says "x"`. Nothing typed: the history pages, or "Type to search the text of pages".
- Backend: `core/src/semantic/hybrid.rs:84` `search_hybrid`, `:187` `search`. Bold parts: `src/lib/text-search.ts:108` `highlightSegments`. Wrapper to port: `src-tauri/src/semantic.rs:264-312` (limits 20 and 50; a loader that uses a cached model but never downloads one).
- Tests: `vault/page-search-history.e2e.ts` "finds a page by its text in Text mode, with its section and snippet", "says when only words were searched".

### shell-62 `object-search`: Text mode keeps up with typing [UI]

- Delta. Person: searches 150 ms after the last key; an older answer never replaces a newer one; the old hits stay while a new search runs, with a spinner "Searching". A failure shows `Search failed: <why>`.
- Backend: `src/lib/text-search.ts:50` `TextSearch`; tickets in `src-tauri/src/semantic.rs:43-90` `IndexGate`.
- Tests: unit `src/lib/text-search.test.ts`.

### shell-63 `object-search`: Search shows the icon of every object type [UI]

- Person: icons match the tree's; a memory has the brain icon and opens in the editor.
- Tests: `vault/object-tree-memory-links.e2e.ts` "marks the memory with its icon in search and opens it".

### shell-64 `command-palette`: Command mode in page search [UI]

- Delta. Person: a leading `>` lists actions; deleting it returns to objects for the same text. No match: `No commands match "x"`.
- Backend: `src/lib/command-mode.ts:31` `searchMode`.
- Tests: `vault/command-palette.e2e.ts` "switches the toolbar search field to commands with > and back to pages without it".

### shell-65 `command-palette`: Open straight in command mode [UI]

- Delta. See "Command mode shortcut".
- Tests: `vault/command-palette.e2e.ts` first case.

### shell-66 `command-palette`: Action matching [UI]

- Delta. Person: a substring of the label first, then of a synonym; inside each, the most recently run first (this run of the app only), then registry order. `>dark` puts the theme switch first.
- Backend: `src/lib/command-mode.ts:81` `matchRank`, `:93` `commandResults`.
- Tests: unit `src/lib/command-mode.test.ts`.

### shell-67 `command-palette`: Running an action [UI]

- Delta. Person: Enter or a click closes search, then runs the action; a dialog it opens has focus.
- Backend: `src/lib/command-mode.ts:115` `runCommand`.
- Tests: `vault/command-palette.e2e.ts` "runs New folder from >folder + Enter with focus in the dialog".

### shell-68 `command-palette`: Command mode without a keyboard [UI]

- Delta. Person: the three mode buttons keep the typed text and swap the prefix (`137` becomes `>137` or `?137`), and follow a prefix typed by hand.
- Backend: `src/lib/command-mode.ts:51` `withSearchMode`.
- Tests: `vault/vault-remove.e2e.ts` "opens command mode from the ⋯ menu and switches back to pages without typing"; `vault/page-search-history.e2e.ts` "keeps the text when switching modes with the buttons".

### shell-69 `search-history`: Record objects opened from search [UI]

- Delta. Person: nothing visible. A hit opened from Objects or Text mode is recorded; opening from anywhere else is not. Must not delay opening; a failed write is only logged.
- Backend: `core/src/search_history.rs:107` `record`.
- Tests: `vault/page-search-history.e2e.ts` "opens the box on the pages opened from search, most often first, selected".

### shell-70 `search-history`: Clear search history [UI]

- Delta. Person: the command "Clear search history" (needs a vault) forgets this vault's history.
- Backend: `core/src/search_history.rs:126` `clear`.
- Tests: `vault/page-search-history.e2e.ts` "forgets the history with Clear search history".

### shell-71 `search-history`: Frecency rank [SHARED]

- Delta. `core/src/search_history.rs:30` `visit_weight`, `:101` `ranked`. Unit tests there.

### shell-72 `search-history`: Search history is per vault and per device [SHARED]

- Delta. `core/src/search_history.rs:41` `history_path`, `:22` 10 visits, `:24` 200 objects.

## 4. Navigation and opening

### shell-73 `navigation-history`: Every object opened in the main area is a history step [UI]

- Person: every page or viewer object opened by any route is a step. Reopening the current one adds nothing; opening after going back drops the steps ahead. Views and attachments opened elsewhere are not steps. Kept in memory only.
- Backend: `src/lib/nav-history.ts:15` `pushStep` (31 lines, port), `stores:1374`.
- Tests: `vault/page-navigation.e2e.ts` "drops the forward history when another page opens"; unit `src/lib/nav-history.test.ts`.

### shell-74 `navigation-history`: Back and Forward reopen a step as its kind opens [UI]

- Person: a deleted object is skipped in the direction of travel. The buttons and commands are offered only when a step that still opens lies that way.
- Backend: `src/lib/nav-history.ts:26` `nextStep`, `stores:2338` `goToStep`.
- Tests: `vault/page-navigation.e2e.ts` "goes back and forward ...", "offers Go back and Go forward ...".

### shell-75 `desktop-uuid-page-navigation`: Vault open restores last page by uuid [UI]

- Person: opening a vault shows its last page; if that is gone, the page titled "Index", else the first page, else the empty state; never an error. An entirely empty vault gets an "Index" page created.
- Backend: `core/src/state.rs:32` `load_state`, `core/src/vault.rs:422` `vault_update_last_page` (call it on every page opened, not for temporary objects). Order of steps: `stores:683-757`. cerbruno today reads only the active vault (`cerbruno/src/vault.rs:92`).
- Tests: `vault/vault-open.e2e.ts` "opens the seeded vault".

### shell-76 `desktop-uuid-page-navigation`: App state tracks current page by uuid [UI]

- cerbruno already opens pages by uuid (`cerbruno/src/app.rs:259`). Keep it so for viewers, history and panels.

### shell-77 `desktop-uuid-page-navigation`: PageMeta carries uuid not slug [SHARED]

- `core/src/page.rs:222` `page_list`.

### shell-78 `desktop-uuid-page-navigation`: page_update_title command [SHARED]

- `core/src/page.rs:58` `page_update_title`. The rename dialog is the editor area's.

### shell-79 `desktop-uuid-page-navigation`: Tauri invoke calls pass uuid [OUT]

- Webview only: there are no invoke calls in cerbruno.

### shell-80 `desktop-uuid-page-navigation`: Remove slug_from_title command [OUT]

- Webview only; already gone.

### shell-81 `os-link-handler`: Open a link given at launch [UI]

- Person: `cerbruno cerbo://<vault>/<uuid>` starts the app and opens that object, switching to its vault first. Errors, as the app's error message: `Cerbo cannot open the link X: it names no object of a vault.`; `The link points to a vault that is not registered here (<id>).`; `Nothing in this vault has the id <uuid>.` A `#term` link opens its ontology.
- Backend: `core/src/uri.rs:61` `parse_object`; `src/lib/system-link.ts:12` (16 lines) and `stores:1554` `openCerboObjectIn`, `:1571`; argument in `src-tauri/src/main.rs:12`.
- Tests: `vault/system-link.e2e.ts` "a link that names no object shows an error", "a handed-over link opens its page in the running window".

### shell-82 `os-link-handler`: Hand a link to the running app [UI]

- Person: a second launch with a link hands it over, exits, and the open window comes to the front and opens it. A stale socket is replaced.
- Backend: `src-tauri/src/link_handler.rs:19-110` (161 lines, port or move to core): one line on `<cache>/desktop-links.sock`. Only one of the two apps can own that socket: cerbruno needs its own name while both are installed. Alternative: Rune's `single_instance` with `App::on_open_url`. On Wayland raising a window needs an activation token.
- Tests: `vault/system-link.e2e.ts`; unit tests in `link_handler.rs:128-160`.

### shell-83 `os-link-handler`: Cerbo handles cerbo links on Linux [OUT]

- Packaging: the desktop entry `src-tauri/cerbo-desktop.desktop:10` with `MimeType=x-scheme-handler/cerbo;`, checked in `nix/pkgs.nix:361`. cerbruno has no package yet and should not claim the scheme while it is the experimental app; do it with its Nix package.

### shell-84 `cerbo-uri-scheme`: URI authority names a vault or the system [SHARED]

- `core/src/uri.rs:21-110`. Use it for every link cerbruno follows or copies; do not port `src/lib/cerbo-uri.ts`.

### shell-85 `cerbo-uri-scheme`: Vault files use the empty authority for their own vault [SHARED]

- `core/src/uri.rs:104` `relativize_text`, applied on every write by `core/src/object.rs:696` `object_write`. cerbruno already saves through `page_write` (`cerbruno/src/vault.rs:79`).

### shell-86 `cerbo-uri-scheme`: Graph names [SHARED]

- `core/src/uri.rs:53` `similarity_graph`, `core/src/rdf.rs:59`.

### shell-87 `cerbo-uri-scheme`: Agent context pages are named by their absolute IRI [SHARED]

- Done by cerboid when a message is sent; the agent panel only passes uuids.

## 5. Right panel

Common facts. Tabs in order: **Attachments, Links, Outline, Agent, History** (the spec lists four; History was added later). The strip is 32px with icons only. A tab that is not visible loads nothing and stays mounted. Registry: `src/lib/right-panels.ts` (158 lines). An object whose kind lacks the remembered tab shows Agent, else its first tab, and the remembered choice stays.

### shell-88 `desktop-right-panel`: Icon tab strip [UI]

- Person: click selects; tooltip `Links (Ctrl+Alt+2)`; Left and Right wrap, Home and End jump. Announced as a tab list.
- Backend: `src/lib/right-panels.ts:34` registry, `:137` `tabForKey`. Rune kit has tabs.
- Tests: `vault/right-panel-tabs.e2e.ts` "shows the icon strip in order, each tab named and with a hotkey tooltip", "switches tab on click".

### shell-89 `desktop-right-panel`: Tab hotkeys and commands [UI]

- Person: `Ctrl+Alt+1..5` and "Show <tab>": hidden panel opens on that tab; another tab is selected; the selected tab hides the panel.
- Backend: `src/lib/right-panels.ts:103` `tabShortcutOutcome`, `stores:522`.
- Tests: `vault/right-panel-tabs.e2e.ts` "opens a hidden panel with the hotkey, switches, and hides on the selected tab".

### shell-90 `desktop-right-panel`: Selected tab is remembered [UI]

- Person: kept across pages and restarts; default and fallback Links.
- Backend: field `right_panel_tab`, `core/src/ui_settings.rs:30`; `src/lib/right-panels.ts:62`.
- Tests: `vault/right-panel-tabs.e2e.ts` "keeps the tab when another page opens", "remembers the tab across a restart".

### shell-91 `desktop-right-panel`: Tab badges [UI]

- Person: Attachments shows a count above zero ("137 attachments" for screen readers, drawn `99+` above 99). Agent shows a dot: hollow "Agent not connected", filled "Agent connected", pulsing "Agent working", amber "Agent waiting for approval".
- Backend: `src/lib/right-panels.ts:79` `tabBadge`, `:92` `badgeText`; data from the attachment and agent areas.
- Tests: `vault/right-panel-tabs.e2e.ts` group "badges".

### shell-92 `desktop-right-panel`: Same tabs in every layout [UI]

- Person: docked, floating and sheet use one strip and one selected tab.
- Tests: `vault/right-panel-tabs.e2e.ts` "uses the same strip and the same selected tab".

### shell-93 `desktop-right-panel`: Sub-panels scroll on their own [UI]

- Person: the strip stays in view; each tab keeps its scroll place while the same page is open.
- Tests: `vault/right-panel-tabs.e2e.ts` "keeps the scroll position when switching tabs and back, with the strip in view".

**Links tab**

### shell-94 `backlinks`: Display backlinks panel [UI]

- Person: three sections: **Backlinks**, **Outgoing links**, **Similar notes**. Texts: "Loading backlinks…", "No pages link here.", "Loading outgoing links…", "This page links to no pages." "Backlinks are temporarily unavailable: another Cerbo process is using the index." "Backlinks are unavailable: <why>". A failure stays inside the section; the page stays editable.
- Backend: `core/src/semantic/backlinks.rs:70` `backlinks`, `:92` `outgoing_links`; messages `src/lib/backlinks.ts:22-45`. "Outgoing links" is in no main spec.
- Tests: `vault/right-panel-tabs.e2e.ts` "shows Backlinks, Outgoing links and Similar notes in Links", "loads backlinks once per page when Links is selected", "sends no links or similar notes request while another tab is selected".

### shell-95 `desktop-backlinks-panel`: backlinks_get queries the semantic index [UI]

- Person: a link added on another page appears here without a restart; while the index is first built the section says it is loading and fills in when ready.
- Backend: `src-tauri/src/index.rs` (703 lines, 576 without tests) has no core equivalent: watcher `:217`, state `:82-112`, worker `:477` (300 ms quiet time, 2 s retry, full scan after lost events), `with_index` `:181`, and the queue `src-tauri/src/semantic.rs:43` `IndexGate`. The index lock refuses a second handle even inside one process, so all index work must go through one queue. Call `core/src/semantic/session.rs:589` `set_sync_watched(true)`.
- Tests: unit tests `src-tauri/src/index.rs:581-703`; e2e as above.

### shell-96 `desktop-backlinks-panel`: Backlinks panel navigates by uuid [UI]

- Person: a click opens the page; a view entry ("View: <title>") switches the sidebar to that view and keeps the page open.
- Tests: `vault/views-in-backlinks.e2e.ts` "lists the view among the backlinks and shows it on click, keeping the page".

### shell-97 `desktop-backlinks-panel`: Backlink entries show their type's icon [UI]

- Person: every entry that is not a note has its tree icon.
- Tests: `vault/object-tree-memory-links.e2e.ts` "shows the memory icon in backlinks and opens it from there".

### shell-98 `desktop-backlinks-panel`: BacklinkEntry carries uuid and title [SHARED]

- `core/src/semantic/backlinks.rs:19`, plus `objectType`.

### shell-99 `backlinks`: Backlinks are queried from the index [SHARED]

- `core/src/semantic/backlinks.rs:70`, ordered by title then uuid; views come from `hasPart`.

### shell-100 `backlinks`: Saving a page never writes to link targets [SHARED]

- `core/src/page.rs:43` `page_write`, which cerbruno already uses.
- Tests: `vault/page-view-clean.e2e.ts` "leaves its files unchanged".

### shell-101 `backlinks`: CLI lists backlinks [OUT]

- CLI.

### shell-102 `desktop-similar-notes-panel`: Similar notes section in the right sidebar [UI]

- Person: up to 10 pages close in meaning, best first, each with its title and a rounded percentage. Only pages. A click opens it. An answer for a page already left is dropped.
- Backend: `core/src/semantic/similarity.rs:832` `similar`. State machine `src/lib/similar-notes.ts:57-143` (189 lines, port); limits and tickets `src-tauri/src/semantic.rs:27-90`, `:316`.
- Tests: unit `src/lib/similar-notes.test.ts`. `vault/right-panel-tabs.e2e.ts` "shows Backlinks, Outgoing links and Similar notes in Links" only checks that the section is there. No e2e case shows a list of similar notes, though the suite already runs with the mock model `CERBO_TEST_MOCK_EMBEDDER` (`core/src/semantic/embed.rs:228`).

### shell-103 `desktop-similar-notes-panel`: Embeddings not enabled [UI]

- Person: "Semantic search is off for this vault. Enable it to compute embeddings and see notes close in meaning. The first time, this downloads the embedding model." and an **Enable** button. Then a 4px bar with "Starting…", "Downloading the embedding model (one time) n / m", "Embedding pages n / m", "Linking similar pages…". Failure: "The embedding model is unavailable. <why>" and **Retry**.
- Backend: `core/src/semantic/similarity.rs:761` `refresh_embeddings`. The download with progress is only in `src-tauri/src/semantic.rs:234-262` and `:354`.
- Tests: unit `src/lib/similar-notes.test.ts`.

### shell-104 `desktop-similar-notes-panel`: The panel never blocks editing [UI]

- Person: typing stays smooth while the section loads, embeds or fails. All of it runs off the UI thread; cerbruno's single "vault" worker thread (`cerbruno/src/worker.rs:42`) must not run it either, or saving waits for the model.
- Tests: none for this section; `editor/typing-latency.e2e.ts` is the nearest.

### shell-105 `desktop-similar-notes-panel`: Empty result [UI]

- Person: "No similar notes yet."
- Tests: unit `src/lib/similar-notes.test.ts`.

**Outline tab**

### shell-106 `desktop-outline-panel`: Outline lists headings [UI]

- Person: heading "Outline"; the page's headings in order, indented by nesting (0.6rem plus 0.9rem per level, not by raw level). Both `#` and underlined headings. Code blocks, HTML blocks and front matter are skipped. None: "This page has no headings."
- Backend: `src/lib/outline.ts:70` `extractHeadings`, `:176` `outlineDepths` (273 lines). In Rust take headings from pulldown-cmark, which `cerbruno/src/preview.rs` already runs; port only the depth rule.
- Tests: `vault/right-panel-tabs.e2e.ts` "lists the headings while typing and skips code blocks", "lists setext headings", "shows an empty state for a page without headings"; unit `src/lib/outline.test.ts` (29 cases, a ready list for Rust).

### shell-107 `desktop-outline-panel`: Outline follows edits [UI]

- Person: a heading appears as it is typed, before any save.
- Tests: `vault/right-panel-tabs.e2e.ts` "adds a heading as it is typed".

### shell-108 `desktop-outline-panel`: Jump to heading [UI]

- Person: a click scrolls the heading to the top and, when writing, puts the caret on it.
- Tests: `vault/right-panel-tabs.e2e.ts` "jumps to a heading and puts the cursor on it in edit mode", "jumps in preview mode".

### shell-109 `desktop-outline-panel`: Current heading is marked [UI]

- Person: the last heading at or above the top edge is bold with a 2px primary line on its left; it follows scrolling. After a jump the clicked one stays marked until the person scrolls or types.
- Backend: `src/lib/outline.ts:190` `currentHeadingIndex`, `:213` `createJumpHold`. Needs the y position of a text offset in the editor.
- Tests: `vault/right-panel-tabs.e2e.ts` "marks the heading the user scrolled into, and follows back to the top".

## 6. Dialogs and help

Common facts. A dialog has 20px padding, 16px between sections, 12px corners, a dimmed backdrop. Rune kit has `overlays/dialog`, but its focus and key rules must be checked against the ones below.

### shell-110 `modal-confirmation-dialogs`: Shared confirmation dialog pattern [UI]

- Person: 400px wide; a round red "!" icon, title, message, then **Cancel** (outline) and the red action. One widget for quit, delete note, remove vault, delete view, discard temporary.
- Backend: `src/lib/ConfirmationDialog.svelte`.
- Tests: `vault/window-toolbar.e2e.ts` "asks before quitting ..."; `vault/vault-remove.e2e.ts` "removes one vault from the list after asking, and keeps its files".

### shell-111 `modal-confirmation-dialogs`: Confirmation dialog keyboard behavior [UI]

- Person: Cancel is selected at first. Arrows switch, Enter runs the selected one, `Esc` or a backdrop click cancels. Every other key is swallowed.
- Tests: none for the arrow keys: add one.

### shell-112 `application-lifecycle`: Keyboard Navigable Dialogs [UI]

- Person: as above, plus Tab.
- Spec not met: the plain dialog ignores Tab; only a dialog with extra content (the quit list of unsaved objects) handles it. This spec wants Tab, `modal-confirmation-dialogs` forbids it. Proposed: let Tab switch too.
- Tests: `vault/agent-temporary-objects.e2e.ts` "Tab reaches every button of the prompt, Esc dismisses it".

### shell-113 `modal-confirmation-dialogs`: Confirmation dialog modal isolation [UI]

- Person: no app hotkey works behind it. Same rule as "Confirmation modal hotkey suppression".
- Tests: unit `src/lib/hotkeys.test.ts`.

### shell-114 `modal-confirmation-dialogs`: Delete confirmation parity [UI]

- Person: "Delete note?", `This will permanently delete "<title>" and all its assets.`, **Delete**, then "Deleting…". Afterwards the first page opens if the deleted one was shown.
- Wrong text in the old app: the object goes to the vault trash and can be restored. Word it truthfully in cerbruno.
- Backend: `core/src/page.rs:53` `page_delete`; flow `stores:2133`.
- Tests: `editor/page-crud-editor.e2e.ts` "deletes the page from the ⋯ menu"; `vault/responsive-layout.e2e.ts` "asks before deleting from the ⋯ menu, with no tree mounted".

### shell-115 `hotkeys-help`: Hotkeys help content [UI]

- Delta `unify-window-toolbar`. Person: title "Keyboard Shortcuts"; groups App actions, Navigation, Sidebar tree, Preview mode, Write mode; label left, key caps right; two columns from 720px, at most 1350px wide, scrolls inside; footer "Press Esc to close". App actions come from the registry, so labels and keys cannot drift.
- Backend: `src/lib/KeyboardHelp.svelte`, `src/lib/actions.ts:615-635`, key names `:677` `hotkeyKeys`.
- Tests: `vault/keyboard-help.e2e.ts` "opens with F1 and lists the five groups", "shows the registry hotkeys of app actions and navigation".

### shell-116 `hotkeys-help`: Hotkeys help entry point [UI]

- Delta. Person: "Keyboard shortcuts" in ⋯, `F1`, and command mode ("hotkeys" finds it).
- Tests: `vault/keyboard-help.e2e.ts` "opens from command mode".

### shell-117 `hotkeys-help`: Hotkeys help dismissal [UI]

- Person: `Esc`, its close button, a backdrop click, or `F1` again. A click inside does not close it.
- Tests: `vault/keyboard-help.e2e.ts` "closes with Escape", "closes with its close button", "closes on a backdrop click but not on a click inside".

### shell-118 `shortcuts-help`: Shortcuts Help Modal [UI]

- The same window as `hotkeys-help`; the two specs should be merged.
- Tests: as above.

### shell-119 `shortcuts-help`: Modal Dismissal [UI]

- The same as "Hotkeys help dismissal".
- Tests: as above.

## 7. Quit and window lifecycle

### shell-120 `application-lifecycle`: Secure Application Exit [UI]

- Delta `unify-window-toolbar` adds Quit in ⋯. Person: `Ctrl+Q`, the close button and ⋯ Quit all ask "Quit Application?", "Are you sure you want to quit?", **Quit**. On Quit: save the open page, save settings, then for a git-backed vault commit its changes ("Committing the vault’s uncommitted changes…"), save the window size, clear temporary objects, exit ("Quitting…").
- If the commit fails nothing exits: "Changes not committed" or "Commit not confirmed", the reason, **Quit anyway** and Cancel. Unsaved temporary objects are listed first, each with "Save to Vault".
- Backend: order in `stores:633` `quitApp`; texts `src/lib/window-chrome.ts:7-38`; commit `src-tauri/src/git_commit.rs:125-183` (10 s budget plus 2 s grace, sends `Call::GitCommit { exit: true }`); `src-tauri/src/lib.rs:470` `app_exit`; `core/src/temporary.rs:126` `clear`.
- Tests: `vault/vault-git-exit.e2e.ts` both cases; `vault/agent-temporary-objects.e2e.ts` group "quitting"; unit `src/lib/exit-commit.test.ts`.

### shell-121 `application-lifecycle`: Window size is saved on every close [UI]

- Person: the next start opens at the last restored size, also after `Alt+F4`. Position and maximized state are not kept. Maximized or minimized: the earlier size stays.
- `Alt+F4` in the old app only saves the size: no question, no exit commit, and an edit inside the autosave delay may be lost. cerbruno already saves the page there (`on_close_request`, `cerbruno/src/app.rs:580`); keep that.
- Backend: field `window_bounds`, `core/src/ui_settings.rs:20`, logical pixels. Rules in `src-tauri/src/window.rs:16-35` (ignore under 320x240 or non-finite), about 100 lines to port.
- Tests: `vault/window-size.e2e.ts` "saves the size on a window-manager close"; unit `src-tauri/src/window.rs:137-163`.

## 8. SPARQL console

### shell-122 `desktop-sparql-console`: Open and close the console [UI]

- Person: "SPARQL Console", 960px wide, from 8% to at most 84% of the height; a six-row monospace field with focus, holding the last query run or an example that lists all pages by title. `Esc`, backdrop or `Ctrl+Shift+E` closes.
- Backend: `src/lib/sparql-console.ts:12` `EXAMPLE_QUERY`; field `last_sparql_query`, `core/src/ui_settings.rs:24`.
- Tests: `vault/sparql-console.e2e.ts` "opens with the example query, focused, and an empty result area", "closes with Ctrl+Shift+E and keeps the last query run for the next open", "closes with Escape".

### shell-123 `desktop-sparql-console`: Run read-only queries [UI]

- Person: **Run** or `Ctrl+Enter`; the button reads "Running…" and is off for an empty query. Hint: "Ctrl + ↵ to run · read-only, prefixes predeclared". An update query answers "Only read-only queries are allowed (SELECT, ASK, CONSTRUCT, DESCRIBE)."; a parse error shows its position; a busy index has its own message. The query is remembered even when it fails.
- Backend: `core/src/semantic/session.rs:442` `query`; errors `src/lib/sparql-console.ts:151` `errorMessage`; `stores:1337`.
- Tests: `vault/sparql-console.e2e.ts` "runs with Ctrl+Enter and shows "No results." for an empty table", "shows an error for a query that does not parse", "refuses a query that would write", "disables Run for an empty query".

### shell-124 `desktop-sparql-console`: Results by query form [UI]

- Person: SELECT gives a table with the count ("137 rows", "1 row"); none: "No results."; ASK: true or false; CONSTRUCT and DESCRIBE: Turtle text, or "# Empty graph". Over 1000: "The result was truncated: only the first 1000 rows are shown." (or "triples"). Before the first run: "Run a query to see results."
- Backend: `src-tauri/src/semantic.rs:418` `sparql_result` cuts at `:32` `SPARQL_ROW_LIMIT`; cells `src/lib/sparql-console.ts:100` `mapTerm` (literal with `@lang` or `^^type`, blank as `_:b`, IRI with prefix).
- Tests: `vault/sparql-console.e2e.ts` "runs the example with the Run button: one row, the Index page as a link", "shows true for an ASK query", "shows Turtle for a CONSTRUCT query"; unit `src/lib/sparql-console.test.ts`.

### shell-125 `desktop-sparql-console`: Object IRIs open pages [UI]

- Person: an IRI of a page of this vault shows as the page's title, a link that closes the console and opens it. In the old app only pages become links, not databases or canvases; cerbruno can use `openTarget` for all.
- Backend: `src/lib/sparql-console.ts:74` `objectUuid`, `:83` `compactIri`; `core/src/uri.rs:79` `object_uuid_in`.
- Tests: `vault/sparql-console.e2e.ts` "opens the page from a result link and closes the console".

### shell-126 `graph-query`: Common prefixes are predeclared [SHARED]

- `core/src/semantic/query.rs:128` `query_prefixes`.

### shell-127 `graph-query`: Queries are read-only [SHARED]

- `core/src/semantic/query.rs:167` `run`.

### shell-128 `graph-query`: Query errors are reported precisely [SHARED]

- The core error text; the console shows it as it is.

### shell-129 `graph-query`: JSON output [OUT]

- CLI output format. The console needs only the terms: use `QueryOutput` (`core/src/semantic/query.rs:15`) directly, no JSON.

### shell-130 `graph-query`: Run a SPARQL query against the vault graph [OUT]

- CLI command.

### shell-131 `graph-query`: Query can come from a file or stdin [OUT]

- CLI.

### shell-132 `graph-query`: Human-readable output by default [OUT]

- CLI.

## 9. Theme and design tokens

### shell-133 `theme-management`: Theme state persistence [UI]

- Person: the choice survives a restart and is applied before the first frame (no flash).
- Backend: field `theme` (`light`, `dark`, `system`), `core/src/ui_settings.rs:11`. cerbruno ignores it and follows the system today.
- Tests: `vault/window-toolbar.e2e.ts` "names the target theme in the ⋯ menu and flips it" (no restart case).

### shell-134 `theme-management`: Theme toggle action [UI]

- Person: `Ctrl+T`, ⋯ and command mode flip light and dark.
- Tests: as above.

### shell-135 `theme-management`: Editor theme consistency [UI]

- Person: editor, code highlighting, tables and icons follow the theme at once. Dark editor background is pure black (`#000000`), unlike the rest (`#0f1117`).
- Tests: none.

### shell-136 `theme-management`: System theme synchronization [UI]

- Person: with "system" chosen, the app follows the desktop as it changes.
- Spec not met: the old app has no control for it; `system` can only be written into `ui.toml`, and the app then overwrites it with the resolved theme. cerbruno has the easier part already (`cx.system_dark()`): offer it as a third choice, and start with it when nothing is saved.
- Tests: none.

### shell-137 `theme-toggle-component`: Theme toggle visual feedback [UI]

- Delta `unify-window-toolbar`: a ⋯ entry, not a button. Person: "Dark theme" with a moon while light, "Light theme" with a sun while dark: it names the target. The main text says the opposite and describes `src/lib/ThemeToggle.svelte`, which nothing uses.
- Tests: `vault/window-toolbar.e2e.ts` as above.

### shell-138 `theme-toggle-component`: Modal-like button behavior [UI]

- Delta. Person: choosing the entry flips the theme and closes the menu.
- Tests: as above.

### shell-139 `design-tokens`: Modal confirmation surface tokens [UI]

- One dialog style for all confirmations. Values for a cerbruno `Kit` theme, from `src/app.css`:

| Token | Light | Dark |
|---|---|---|
| background / text | `#ffffff` / `#1a1a1a` | `#0f1117` / `#e8eaed` |
| editor background | `#ffffff` | `#000000` |
| sidebar, toolbar | `#f8fafc` | `#161b22` |
| border | `#e2e8f0` | `#2d3748` |
| hover / active surface | `#f1f5f9` / `#e2e8f0` | `#1e2535` / `#252d3d` |
| primary / hover | `#3b82f6` / `#2563eb` | `#60a5fa` / `#93c5fd` |
| text on primary | `#ffffff` | `#0f1117` |
| link | `#2563eb` | `#93c5fd` |
| danger | `#dc2626` | `#f87171` |
| muted text | `#64748b` | `#94a3b8` |

- Radius 6px, dialogs 12px. Interface font Inter 15px.

### shell-140 `design-tokens`: Modal confirmation action tokens [UI]

- Filled danger button to confirm, outline button to cancel.

### shell-141 `design-tokens`: Modal confirmation focus state tokens [UI]

- The selected button has a 2px primary outline, also when chosen with arrows.

### shell-142 `design-tokens`: Highlighted item tokens [UI]

- One highlight for tree rows, menus and lists.
- Spec not met: the selected search hit is solid primary blue with white text. Use the shared highlight in cerbruno.

### shell-143 `design-tokens`: Compact control density [UI]

- 32px controls, 28px small. The 44px touch size is phone only and out.

### shell-144 `design-tokens`: Quiet focus ring [UI]

- A soft 2px ring in transparent primary that moves nothing.

### shell-145 `design-tokens`: Compact dialog frame [UI]

- 20px padding, 16px gaps, 12px corners.

### shell-146 `design-tokens`: One primary action per dialog [UI]

- At most one filled button.

### shell-147 `design-tokens`: Quiet hover and active states [UI]

- Hover and press use the muted surfaces, never a blue fill.

### shell-148 `design-system-catalog`: Every design system widget is cataloged [OUT]

- Catalog of the Svelte widgets. A headless `--snap` gallery of cerbruno widgets would be a separate change.

### shell-149 `design-system-catalog`: An entry shows every variant, size and state [OUT]

- Catalog.

### shell-150 `design-system-catalog`: Both themes [OUT]

- Catalog.

### shell-151 `design-system-catalog`: Runs on its own [OUT]

- Catalog.

### shell-152 `design-system-catalog`: Not part of the app bundle [OUT]

- Catalog, build tooling.

## 10. Search and index engine (no UI of its own)

### shell-153 `semantic-search`: Embeddings are opt-in per vault [SHARED]

- `core/src/semantic/similarity.rs:198` `has_embeddings`. cerbruno must never enable them by itself: only the Enable button does.

### shell-154 `semantic-search`: Saving a page does not compute embeddings [SHARED]

- The save path in core does not. The old app embeds changed pages every 10 minutes in the background (`src-tauri/src/index.rs:22`, `:554`; `src-tauri/src/semantic.rs:219`): that timer has to be ported with the index worker.

### shell-155 `semantic-search`: Embeddings are computed locally [SHARED]

- `core/src/semantic/embed.rs:53` `FastEmbedder`.

### shell-156 `semantic-search`: Model is downloaded on first use [SHARED]

- `core/src/semantic/model.rs:133` `ensure_cached_model`. Text search must not start a download; only Enable may.

### shell-157 `semantic-search`: Model files are pinned and verified [SHARED]

- `core/src/semantic/model.rs:116` `verify_model_dir`.

### shell-158 `semantic-search`: Model can be provided without a download [SHARED]

- `core/src/semantic/model.rs:75` `CERBO_MODEL_DIR`, `:177` `resolve_model_dir`.

### shell-159 `semantic-search`: Search works across Russian and English [SHARED]

- The model. Quality test: `core/tests/search_quality.rs`.

### shell-160 `semantic-search`: Implicit similarity links in the index [SHARED]

- Delta `improve-search` applies. `core/src/semantic/similarity.rs:226`.

### shell-161 `semantic-search`: Results can be filtered through the graph [SHARED]

- Delta `improve-search` applies. `core/src/semantic/similarity.rs:158` `SearchOptions`. No desktop control uses the filter.

### shell-162 `semantic-search`: Search pages by meaning [OUT]

- Delta `improve-search` applies. CLI `cerbo search`. In the app it is Text mode.

### shell-163 `semantic-search`: Find similar pages [OUT]

- CLI `cerbo similar`. In the app it is the Similar notes section.

### shell-164 `semantic-search`: JSON output for search commands [OUT]

- Delta `improve-search` applies. CLI.

### shell-165 `semantic-search`: What is embedded for a page [SHARED]

- Delta `improve-search`. `core/src/semantic/passage.rs:138`.

### shell-166 `semantic-search`: Long pages are embedded in sections [SHARED]

- Delta. `core/src/semantic/passage.rs:269`.

### shell-167 `semantic-search`: Memories never take a result slot [SHARED]

- Delta. Core leaves them out before the limit.

### shell-168 `semantic-search`: Index status counts what it says [OUT]

- Delta. An MCP answer (`Call::IndexStatus`).

### shell-169 `full-text-search`: Word index without a model [SHARED]

- Delta `improve-search`. `core/src/semantic/lexical/words.rs:207` `search_words`.

### shell-170 `full-text-search`: Word forms match in Russian and English [SHARED]

- Delta. `core/src/semantic/lexical/tokenize.rs:69`.

### shell-171 `full-text-search`: Ranking by relevance [SHARED]

- Delta. `core/src/semantic/lexical/mod.rs:142`.

### shell-172 `full-text-search`: search_text keeps exact phrases [OUT]

- Delta. MCP tool. A query in double quotes works in Text mode through hybrid search.

### shell-173 `hybrid-search`: Merge word and meaning rankings [SHARED]

- Delta. `core/src/semantic/hybrid.rs:84`.

### shell-174 `hybrid-search`: Hybrid hit score and matched rankings [SHARED]

- Delta. `core/src/semantic/hybrid.rs:50` `HybridHit`. The app shows neither the score nor the rankings.

### shell-175 `hybrid-search`: Hybrid falls back to words [SHARED]

- Delta. `core/src/semantic/hybrid.rs:30` `NOTE_NO_EMBEDDINGS`; Text mode shows that note.

### shell-176 `hybrid-search`: Filters and memories before the limit [SHARED]

- Delta. `core/src/semantic/hybrid.rs:84`.

### shell-177 `hybrid-search`: MCP search_hybrid tool [OUT]

- Delta. MCP.

## In the specs, not in the old app

- `desktop-window-toolbar` "Search field": tooltip "Search pages or > command" is not used.
- `design-tokens` "Highlighted item tokens": search uses its own blue selection.
- `theme-management` "System theme synchronization": no control, and a hand-written `system` is overwritten.
- `theme-toggle-component` main text: describes an unused component.
- `application-lifecycle` "Keyboard Navigable Dialogs": Tab does nothing in the plain confirmation.
- `desktop-right-panel` lists four tabs; the app has five.
- `unify-window-toolbar`: the page path with folder segments, the search field, "• Unsaved" text, the mode toggle in the toolbar and the Backlinks/Similar/Files sheet are gone from the app. Its tasks 2.1, 2.5 and 4.1 are unticked although their code exists.

## In the app, in no spec of this area

- shell-178. **Outgoing links** section in the Links tab (`src/lib/LinksPanel.svelte`).
- git-13 and git-17, tree-41, shell-89. **History** tab with `Ctrl+Alt+5`, and the vault history and trash buttons in the toolbar.
- shell-179. **Empty states**: "Select a page from the sidebar, or create a new one."; "Welcome to Cerbo. Add a vault to begin." with "Add vault to begin", "New vault", "Add vault from git"; in the sidebar "Add a vault to get started." (`src/routes/+page.svelte`, `layout.svelte`).
- shell-180. **Error toast**: bottom right, red, "Dismiss", gone after 5 seconds (`stores:2396`). An older error's timer also clears a newer error; do not copy that.
- shell-181. **About Cerbo**: version, build and paths, "Copy info" / "Copied", "Close" (`src/lib/AboutDialog.svelte`, data `src-tauri/src/info.rs:28-78`).
- tree-57. **Outside links**: `http`, `https`, `mailto`, `tel` and `tg` open in the system's application (`src-tauri/src/navigation.rs:25`). Rune: `Tx::open_url`.
- shell-182. **Opening a vault** also refreshes the guide in `AGENTS.md`, moves a leftover `tree.toml`, migrates ontology files, takes back an interrupted import and starts the watcher (`src-tauri/src/lib.rs:487-542`). All steps are core functions; the order lives only there. cerbruno does none of them (`cerbruno/src/vault.rs:27`).
- shell-183. **Starting the app** also renames id-named vault folders, takes the shared app lock (`core/src/app_lock.rs:32`), clears old temporary objects and starts the daemon link (`src-tauri/src/lib.rs:245-305`). Without the app lock other Cerbo processes do not know cerbruno is running.
- shell-184, left out: `cerbo vault list` lists the vaults, and About Cerbo names the folders. **`--info`** and `--debug` arguments (`src-tauri/src/main.rs:12`).
- shell-185. **`--version`** and `--help`; a wrong argument is an error (`src-tauri/src/main.rs:8`).
- shell-186. **The window title** names the open object and the vault.
- vault-104. **"Opening vault…"** covers the window until another vault is open (`src/routes/+layout.svelte:470`). cerbruno says it in a corner, and the old vault stays usable.
- tree-40. **Hidden sidebar peeks** when the pointer is within 8px of the left edge (`sidebar-navigation` spec, sidebar area; `layout.svelte:97`).
- editor-65 to 67. **Fullscreen picture viewer** (`visual-zoom` spec, viewer area).

## Notes for the tests

- The old e2e cases click in a WebKit window. cerbruno's tests run headless in process (`cerbruno/tests/app.rs`): they can press keys, resize and read the element tree, so most UI entries can be covered there. Window moving, native resizing, raising the window and the system folder picker need a real display or a seam.
- Every hotkey, menu entry and help line should be tested from the registry table, once, rather than one by one.
- The unit tests named above (`actions`, `layout`, `outline`, `search-results`, `text-search`, `similar-notes`, `sparql-console`, `nav-history`, `command-mode`, `zoom`, `right-panels`) list the edge cases; port them with the logic.
