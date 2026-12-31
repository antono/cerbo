# Inventory: application shell

Area: window, toolbar, layout, panels, themes, zoom, shortcuts, dialogs, search and command palette, navigation history, start and exit, links from the system.

Written from the specs, the Svelte/TypeScript code and the Tauri crate at version 0.2.21. Where spec and code differ, the row says so and section 6 collects the differences. No code was run for this document.

Conventions:

- **Weight**: 1 small, 2 medium, 3 large or central to the app.
- **Verdict**: `port`, `port (adapt)` (same purpose, native form) or `skip` with a reason.
- "none" in the e2e column means that no existing e2e spec covers the row; most of those have vitest unit tests beside the source, worth porting as Rust unit tests.
- Source paths are relative to the repository root. `+layout` is `src/routes/+layout.svelte`, `+page` is `src/routes/+page.svelte`, `stores` is `src/lib/stores.svelte.ts`.
- E2e files are under `e2e/specs/vault/` unless a folder is given.
- Numbers used as examples are 137.

Other inventories own the detail of: page tree and views, editor and preview, git dialogs and history, agent chat, attachments, databases, canvases, ontologies, vault create/clone/import/migrate. This document covers how the shell opens and hosts them.

## 1. Features

### 1.1 Process, start and window

| id | feature | exact behaviour | spec requirement | current source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| shell-01 | Command line | Options `--debug` ("Show verbose debug info": prints `Debug mode enabled`, sets `RUST_BACKTRACE=1`), `--info`, `--version`, and one optional positional `LINK`. `--version` prints a constant `0.1.0`, not the real version: a bug, print the real one | none (desktop entry: os-link-handler) | src-tauri/src/main.rs | none | 1 | port |
| shell-02 | `--info` output | Prints `Config:  <dir>`, `Cache:   <dir>`, a blank line, then `No vaults registered` or `Vaults: N registered` with one `├── name (path) - N pages` line per vault. Home is shown as `~`. No window opens | none | src-tauri/src/main.rs | none | 1 | port |
| shell-03 | Desktop entry | `Name=Cerbo`, `Comment=A minimalist personal knowledge base`, `Exec=cerbo-desktop %u`, `MimeType=x-scheme-handler/cerbo;`, `Categories=Office;Utility`, `StartupWMClass=cerbo-desktop`. The GTK application id must agree with the entry's file name or `StartupWMClass`, else docks show no icon | os-link-handler: Cerbo handles cerbo links on Linux | src-tauri/cerbo-desktop.desktop | none | 1 | port |
| shell-04 | Several app processes | Starting the app without a link always opens another process and window. Only a start *with* a link hands over. So the `gtk::Application` needs `ApplicationFlags::NON_UNIQUE` | os-link-handler: Hand a link to the running app | src-tauri/src/link_handler.rs | none | 1 | port |
| shell-05 | Start order | Context (config and cache dirs, migration, default `vaults.toml`, `ui.toml`, `state.toml`), rename id-named vault folders, listen on the link socket, take the shared app lock, clear temporary objects, start the daemon link, restore the window size; then the UI: object types, UI settings with zoom, theme, vault list, pending move, open the active vault, open a link given at launch | application-lifecycle; os-link-handler: Open a link given at launch | src-tauri/src/lib.rs, +layout | vault-open | 3 | port |
| shell-06 | Window title | `<object> — <vault>` with an object open, the vault name alone without one, `Cerbo` with neither. The title of an open viewer (image, database, canvas...) wins over the page's | desktop-window-toolbar: Page path and page menu | src/lib/toolbar.ts `windowTitle` | attachment-viewers | 1 | port |
| shell-07 | No native frame | The window has no system title bar. The app's own toolbar is the only bar | desktop-window-chrome: Window opens without a native frame; App-drawn title bar | src-tauri/tauri.conf.json, src/lib/WindowToolbar.svelte | window-toolbar | 2 | port |
| shell-08 | Move and maximize by the bar | Dragging any part of the toolbar that is not a control moves the window; a double click there toggles maximize. Controls do not drag | desktop-window-toolbar: Toolbar drags the window | src/lib/WindowToolbar.svelte | none | 1 | port |
| shell-09 | No minimize or maximize buttons | Only a close button, at the far right. Do not show the system's decoration layout | desktop-window-chrome: Close button inside the app | src/lib/WindowToolbar.svelte | window-toolbar | 1 | port |
| shell-10 | Resize from edges and corners | All four edges and corners resize the frameless window, on X11 and Wayland | desktop-window-chrome: Window stays resizable without a frame | Tauri runtime | none | 1 | port |
| shell-11 | Corners and shadow | 10 px rounded corners and a shadow; square corners when maximized or fullscreen | desktop-window-chrome: Window corners and shadow | src/app.css, +layout | none | 1 | port |
| shell-12 | Minimum and default size | Default 800x600, minimum 360x480 logical px | desktop-responsive-layout: Minimum window size | src-tauri/tauri.conf.json | window-size | 1 | port |
| shell-13 | Window size restored | The size of the last close is used at start. Ignored when smaller than 320x240 or not finite. A size between 320x240 and 360x480 is then raised by the window minimum | application-lifecycle: Window size is saved on every close | src-tauri/src/window.rs `restorable` | window-size | 2 | port |
| shell-14 | Window size saved | Saved in logical px on every close: close from the window manager, close button, Quit. Not saved while maximized or minimized, so the last normal size stays | application-lifecycle: Window size is saved on every close | src-tauri/src/window.rs `savable` | window-size | 2 | port |
| shell-15 | Close by the window manager | Today it saves the size and ends at once: **no** quit prompt, no commit at exit, no list of temporary objects (they are cleared at the next start). See open question 1 | application-lifecycle: Secure Application Exit | src-tauri/src/lib.rs `on_window_event` | window-size | 2 | port |
| shell-16 | Loading overlay | Over the main area: spinner with `Opening vault…`, `Adding vault...` or `Loading…` | none | +layout | none | 1 | port |
| shell-17 | Error toast | Bottom right, red, role alert: the text and a `Dismiss` button; hides itself after 5 s. Today the timer of an older error can hide a newer one; do not copy that | none | stores `setError`, +layout | system-link | 1 | port |
| shell-18 | Guide warnings | Warnings gathered during vault work are shown, one line each: `Warning: <text>` | none | src-tauri/src/lib.rs `off_main_reporting`, +layout | none | 1 | port |
| shell-19 | Interrupted vault move bar | Under the toolbar when a vault move was cut short, for any open vault: `The move of “<name>” was cut short`, from and to paths, `Finish it here or with cerbo vault move <id>.`, button `Finish move`, `Moving…` while busy, error line | vault-storage (other area) | src/lib/MoveOfferBar.svelte | vault-storage | 1 | port |

### 1.2 Empty states and main area

| id | feature | exact behaviour | spec requirement | current source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| shell-20 | No vault: main area | `Welcome to Cerbo. Add a vault to begin.` with buttons `Add vault to begin`, `New vault`, `Add vault from git` | none | +page | empty/empty-state | 1 | port |
| shell-21 | No vault: sidebar | `Add a vault to get started.` and `Add Vault`; the toolbar shows `Add vault` instead of the vault name, New is disabled | desktop-window-toolbar: Vault menu | +layout, src/lib/WindowToolbar.svelte | empty/empty-state | 1 | port |
| shell-22 | Vault open, no page | `Select a page from the sidebar, or create a new one.` | none | +page | none | 1 | port |
| shell-23 | What the main area shows | First match of: diff preview, vault history, trash, object viewer, page editor, empty state | none | +page | vault-git-vault-history | 2 | port |
| shell-24 | First object after opening a vault | An empty vault gets a new page `Index`. Else the last open page, else `Index`, else the first page | none | stores `openVault` | vault-open | 1 | port |
| shell-25 | Floating mode button | 44 px circle, 1rem from the bottom right of the main area. Pencil (go to edit) in preview, eye (go to preview) in edit. Shown only when a page or an editable viewer is open. Same action as Ctrl+E | desktop-window-toolbar: Edit and preview toggle | +page | window-toolbar | 2 | port |
| shell-26 | Temporary object bar | A temporary object has a tinted background and a bar: `Temporary <note/database/canvas>`, `It is not in your vault and is deleted when Cerbo closes.`, `Discard`, `Save to Vault` / `Saving…` | temporary-objects (other area) | src/lib/TemporaryBar.svelte | agent-temporary-objects | 2 | port |

### 1.3 Toolbar

| id | feature | exact behaviour | spec requirement | current source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| shell-27 | One toolbar, control order | 43 px bar over the whole width. Left to right: vault, page tree toggle, New, Back, Forward, free space, search, git status, Vault history, Trash, right panel toggle, ⋯, separator, close. Buttons 28 px high. The spec's order omits Vault history and Trash; the code has them | desktop-window-toolbar: Toolbar control order; One toolbar at the top of the window | src/lib/WindowToolbar.svelte | window-toolbar | 3 | port |
| shell-28 | No page title or path in the bar | They are only in the window title and the tree | desktop-window-toolbar: Page path and page menu | src/lib/WindowToolbar.svelte | window-toolbar | 1 | port |
| shell-29 | Accessible names | Every icon button has a name: `Page tree`, `New`, `Right panel`, `More actions`, `Quit Cerbo`, and so on | desktop-window-toolbar: Toolbar control order | src/lib/WindowToolbar.svelte | window-toolbar | 1 | port |
| shell-30 | Tooltips | `<label> (<hotkey>)`, or only the label without a hotkey. Example: `Quit Cerbo (Ctrl+Q)`. Search shows `Search pages (Ctrl+P)`; the spec wants `Search pages or > command` | desktop-window-toolbar: Search field | src/lib/toolbar.ts `controlTitle` | none | 1 | port |
| shell-31 | Vault button | App icon, vault name (at most 14rem, ellipsis), chevron. Opens the vault selector | desktop-window-toolbar: Vault menu | src/lib/WindowToolbar.svelte | vault-open | 1 | port |
| shell-32 | Panel toggles | Page tree and right panel buttons show a pressed state while their panel is on screen | desktop-window-toolbar: Panel toggles | src/lib/WindowToolbar.svelte | window-toolbar | 1 | port |
| shell-33 | Back and Forward buttons | Disabled at the end of the history. The enabled state looks only at the index, so a button can be enabled while every step behind it is gone; then pressing does nothing | navigation-history | src/lib/WindowToolbar.svelte | page-navigation | 1 | port |
| shell-34 | Search button | Icon only, at most 48 px wide. Opens search with an empty query | desktop-window-toolbar: Search field | src/lib/WindowToolbar.svelte | window-toolbar | 1 | port |
| shell-35 | Git status | Only for git-backed vaults: number of changes, `↑n`, `↓n`; tooltip in words, see 3.2. Click opens or closes the Commit dialog. Refreshed every 15 s, on window focus, on vault change and 400 ms after a save or a change of the lists | vault-git (other area) | src/lib/GitStatusIndicator.svelte, src/lib/git-status.ts | vault-git-commit | 2 | port |
| shell-36 | Vault history button | Label `Vault history`; only for git-backed vaults; toggles the history in the main area | vault-history-view (other area) | src/lib/WindowToolbar.svelte | vault-git-vault-history | 1 | port |
| shell-37 | Trash button | In every vault, with a badge counting trashed objects. Refreshed 300 ms after list changes and on window focus | object-trash, trash-view (other area) | src/lib/WindowToolbar.svelte | vault-git-vault-history | 1 | port |
| shell-38 | Save dot | 6 px dot on ⋯ while the open page has unsaved changes; the button is then named `More actions (unsaved changes)`, the dot `Unsaved changes`. Gone after the autosave | desktop-window-toolbar: Save state in the toolbar | src/lib/WindowToolbar.svelte | window-toolbar | 1 | port |
| shell-39 | Close button | 44 px wide, full height, red (#ef4444) with a white icon on hover and focus. Closes other dialogs, then opens the quit prompt | desktop-window-chrome: Close button inside the app | src/lib/WindowToolbar.svelte, src/lib/window-chrome.ts | window-toolbar | 1 | port |
| shell-40 | New menu | `Note` (hint Ctrl+N), `View`, `Database`, `Canvas`, `Folder`, in this order. The list comes from the object kinds that can be created. Folder asks for a name first; the others are made at once as "Untitled…" | desktop-window-toolbar; object-creation (other area) | src/lib/WindowToolbar.svelte, src/lib/object-kinds/registry.ts, src/lib/object-kinds/menu.ts | object-creation | 2 | port |
| shell-41 | ⋯ menu: page entries | With a page open, first: `Rename note`, `Move note`, `Copy link`, `Reveal in tree`, `Delete note`. They act on the last open page even while a viewer covers it (existing quirk; act on the shown object, or hide them) | desktop-window-toolbar: Page path and page menu | src/lib/WindowToolbar.svelte, src/lib/actions.ts `PAGE_MENU` | window-toolbar, editor/page-crud-editor | 2 | port |
| shell-42 | ⋯ menu: app entries | Then: `Show all commands`, theme, `Zoom in`, `Zoom out`, `Reset zoom`, `SPARQL console`, `New folder`, `Vault info`, `Git credentials`, `Keyboard shortcuts`, `About Cerbo`, `Quit`. Entries that do not apply are left out. Hotkeys at the right. No git sync entry | desktop-window-toolbar: Overflow menu | src/lib/actions.ts `OVERFLOW_MENU` | window-toolbar | 2 | port |
| shell-43 | Menu keyboard | Up/Down and j/k move and wrap, skip disabled entries; Enter runs; Esc closes and returns focus. The first enabled entry is focused on open | desktop-window-toolbar: Toolbar menus work from the keyboard | src/lib/RowMenu.svelte | window-toolbar | 2 | port |
| shell-44 | Menu closing | Closes on a press outside, on window focus loss and on resize; stays inside the window with a 4 px margin. A press on the button of the open menu closes it and does not open it again (today a 300 ms guard) | desktop-window-toolbar: Toolbar menus work from the keyboard | src/lib/RowMenu.svelte, src/lib/toolbar.ts `shouldOpenMenu` | none | 1 | port |

### 1.4 Layout and panels

| id | feature | exact behaviour | spec requirement | current source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| shell-45 | Width classes | wide from 1000 px, medium 700 to 999, narrow below 700, measured in px after the interface zoom | desktop-responsive-layout: Width classes | src/lib/layout.ts `widthClassFor` | responsive-layout | 2 | port |
| shell-46 | Wide layout | Tree and right panel are docked beside the editor, each shown or hidden by its own stored flag | desktop-responsive-layout: Wide layout | src/lib/layout.ts, +layout | responsive-layout | 2 | port |
| shell-47 | Medium layout | The tree stays docked. The right panel floats over the editor, does not change its width, no dimming; width is the smaller of the stored width and the window minus 48 px; slides in 160 ms | desktop-responsive-layout: Medium layout | src/lib/PanelOverlay.svelte | responsive-layout | 2 | port |
| shell-48 | Narrow layout: drawer | The tree is a drawer from the left over a dimmed editor, with the vault button and New at its top. Picking an object closes it | desktop-responsive-layout: Narrow layout | src/lib/PanelOverlay.svelte | responsive-layout | 2 | port |
| shell-49 | Narrow layout: sheet | The right panel is a sheet from the bottom, 60% of the height, dimmed editor, same tabs | desktop-responsive-layout: Narrow layout | src/lib/PanelOverlay.svelte | responsive-layout, right-panel-tabs | 2 | port |
| shell-50 | Narrow toolbar | Drops vault, New, Forward and the right panel toggle. The tree toggle shows ☰. ⋯ starts with `Go forward` and `Show right panel`. Targets are 32 px, close 36 px | desktop-responsive-layout: Narrow toolbar | src/lib/toolbar.ts `overflowMenuIds` | responsive-layout | 2 | port |
| shell-51 | One overlay at a time | Opening one floating panel closes the other. It never changes the stored flags | desktop-responsive-layout: Overlays close predictably | src/lib/layout.ts `togglePanel` | responsive-layout | 1 | port |
| shell-52 | Closing an overlay | By Esc (an open menu or popover inside closes first), a press outside (swallowed: it does not reach the editor), its own toggle, or crossing a width class | desktop-responsive-layout: Overlays close predictably | src/lib/PanelOverlay.svelte | responsive-layout | 2 | port |
| shell-53 | Docked state comes back | Back in the wide class, the panels that were docked are shown again | desktop-responsive-layout: Docked panel state is kept per width class | src/lib/layout.ts `changeWidthClass` | responsive-layout | 1 | port |
| shell-54 | Editor keeps 360 px | Docked panels give way: the right panel first, down to 250, then the tree, down to 200. Stored widths stay and come back in a wider window | desktop-responsive-layout: Editor keeps its width | src/lib/layout.ts `dockedWidths` | responsive-layout | 2 | port |
| shell-55 | Resize the tree | Drag its edge: 200 to 600 px, default 260. Saved on release | desktop-responsive-layout: Wide layout | stores, +layout | none | 1 | port |
| shell-56 | Resize the right panel | Drag its edge: 250 px to the larger of 600 px and half the window, default 280. **Not** saved today: it is 280 again after a restart. Saving it is a small gain but needs a new field in core `UiSettings` | desktop-right-panel | src/lib/layout.ts `rightPanelMax` | none | 1 | port |
| shell-57 | Peek at the hidden tree | Tree hidden, not narrow, mouse at 8 px or less from the left edge: the tree slides over the editor (150 ms, stored width) without moving it; it hides when the pointer passes its right edge. Mouse only | sidebar-navigation: The hidden sidebar comes back at the left edge | +layout | sidebar-edge-reveal | 2 | port |
| shell-58 | Panel state remembered | Shown/hidden for both panels, tree width and right tab are stored in `ui.toml` | desktop-right-panel: Selected tab is remembered | stores `saveUiSettings` | right-panel-tabs | 1 | port |

### 1.5 Right panel frame

| id | feature | exact behaviour | spec requirement | current source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| shell-59 | Icon tab strip | `Attachments`, `Links`, `Outline`, `Agent`, `History`, icons only, tooltip with name and hotkey. The spec lists four; the code has History as fifth | desktop-right-panel: Icon tab strip | src/lib/RightSidebarPanel.svelte, src/lib/right-panels.ts | right-panel-tabs | 2 | port |
| shell-60 | Strip keyboard | Left/Right move and wrap, Home and End jump; only the tabs of the open object count | desktop-right-panel: Icon tab strip | src/lib/right-panels.ts `tabForKey` | none | 1 | port |
| shell-61 | Attachment badge | Count above zero, capped as `99+`, visible whichever tab is selected. Name becomes `Attachments, 137 attachments` | desktop-right-panel: Tab badges | src/lib/right-panels.ts `tabBadge` | right-panel-tabs | 1 | port |
| shell-62 | Agent badge | Status dot: connected, working, approval, disconnected. Names: `Agent connected`, `Agent working`, `Agent waiting for approval`, `Agent not connected` | desktop-right-panel: Tab badges | src/lib/right-panels.ts | right-panel-tabs | 1 | port |
| shell-63 | Tabs per object kind | A page has all five; database, canvas, ontology and attachment have Links, Agent, History. If the remembered tab is missing: Agent, else the first. The remembered tab does not change | desktop-right-panel: Selected tab is remembered | src/lib/right-panels.ts, src/lib/panel-subject.ts | right-panel-tabs | 1 | port |
| shell-64 | Default tab | `links` when nothing or an unknown value is stored; kept when another page opens and after a restart | desktop-right-panel: Selected tab is remembered | src/lib/right-panels.ts `parseRightPanel` | right-panel-tabs | 1 | port |
| shell-65 | Tab hotkeys | Ctrl+Alt+1 to 5. Panel hidden: show it on that tab. Shown on another tab: switch. Already on that tab: hide the panel | desktop-right-panel: Tab hotkeys and commands | src/lib/right-panels.ts `tabShortcutOutcome` | right-panel-tabs | 2 | port |
| shell-66 | Lazy and lasting sub-panels | A hidden sub-panel loads nothing. Each keeps its own scroll position when tabs change; the strip stays in view | desktop-right-panel: Sub-panels scroll on their own | src/lib/RightSidebarPanel.svelte | right-panel-tabs | 2 | port |
| shell-67 | Needs an open object | Without one there is no right panel, though its flag stays | desktop-right-panel: Same tabs in every layout | +layout | none | 1 | port |

### 1.6 Theme, zoom, look

| id | feature | exact behaviour | spec requirement | current source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| shell-68 | Toggle theme | Ctrl+T, ⋯ entry and command. The entry names the target: `Dark theme` while light, `Light theme` while dark. Works over open dialogs | theme-management: Theme toggle action; theme-toggle-component | src/lib/actions.ts, stores | window-toolbar | 2 | port |
| shell-69 | Theme remembered | `theme` in `ui.toml`: `light`, `dark` or `system`; `light` when unset | theme-management: Theme state persistence | stores | none | 1 | port |
| shell-70 | Follow the system theme | The spec wants a `system` choice that follows the desktop live. The code can read `system`, offers no way to choose it, and writes the resolved mode back at the next save. With `AdwStyleManager` it is nearly free: store it and honour it; whether to show it is open question 4 | theme-management: System theme synchronization | +layout | none | 1 | port (adapt) |
| shell-71 | Editor and code follow the theme | Editor, preview, code colours and diagrams change at once with the theme | theme-management: Editor theme consistency | src/app.css | none | 2 | port |
| shell-72 | Interface zoom | Ctrl+Shift+= in, Ctrl+Shift+- out, Ctrl+Shift+0 reset; also in ⋯ and as commands. Scales the whole interface. Levels 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200%. Bound to physical keys | keyboard-shortcuts: Interface Zoom Shortcuts | src/lib/zoom.ts, src/lib/actions.ts | interface-zoom | 3 | port (adapt) |
| shell-73 | Zoom labels | Entries name the next level: `Zoom in (125%)`, `Zoom out (90%)`, `Reset zoom (100%)`; at a limit the action stays there | keyboard-shortcuts: Interface Zoom Shortcuts | src/lib/actions.ts | interface-zoom | 1 | port |
| shell-74 | Zoom remembered | `zoom` in `ui.toml`; junk reads as 1, values are clamped to 0.5 to 2, a value between levels steps to the next level | keyboard-shortcuts: Interface Zoom Shortcuts | src/lib/zoom.ts | interface-zoom | 1 | port |
| shell-75 | Design tokens | Colours, sizes and radii in section 4, both themes | design-tokens (all) | src/app.css | none | 2 | port |
| shell-76 | Icons | Lucide icons in the text colour, never emoji. Object icons: Note FileText, Ontology BookA, View ListTree, Database Database, Canvas Waypoints, Memory Brain, Attachment Paperclip (image FileImage, PDF FileText) | icon-system | src/lib/object-icons.ts | none | 2 | port |
| shell-77 | Widget showcase | Every widget with its states in both themes, runnable alone (`bun run catalog`), not in the app bundle. Native form: a cargo example `gallery` in the new crate | design-system-catalog | catalog/ | none | 1 | port (adapt) |

### 1.7 Shortcuts

| id | feature | exact behaviour | spec requirement | current source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| shell-78 | One action registry | Toolbar, menus, hotkeys, help and palette all read one list: id, label (may depend on state), synonyms, hotkey, when it applies, run. See 3.1 | command-palette: Every action is listed | src/lib/actions.ts, src/lib/action-host.ts | command-palette | 3 | port |
| shell-79 | Hotkey matching | Modifiers match exactly. A letter matches by the key's Latin symbol; on a layout without Latin letters (Russian) by the physical key. So Ctrl+P works on a Russian layout and follows the letters on Dvorak | keyboard-shortcuts: Cross-Platform Key Mapping | src/lib/actions.ts `pressedKey` | none | 3 | port |
| shell-80 | Mac keys | Cmd in place of Ctrl | keyboard-shortcuts: Cross-Platform Key Mapping | src/lib/hotkeys.ts | none | 1 | skip: the relm4 desktop targets Linux |
| shell-81 | Hotkeys and dialogs | With a confirmation, migration, not-fetched or folder-rename dialog open: none. With any other dialog, search or menu open: only those marked "over dialogs", which first close what is open | global-hotkeys: Confirmation modal hotkey suppression; Confirmation modal active-state gating; Non-confirmation shortcuts preserved | src/lib/action-host.ts, src/lib/hotkeys.ts | keyboard-help | 2 | port |
| shell-82 | Hotkeys and typing | Alt+arrows are ignored while a text field has focus. Plain keys (J, K, r, m, Del, i, j, k) work only in preview and outside text fields | keyboard-shortcuts: Preview Mode Page Operations | src/lib/actions.ts | page-navigation | 2 | port |
| shell-83 | Unavailable action keeps its key | A key that matches an action that does not apply does nothing and does not reach the widget below | none | src/lib/action-host.ts | none | 1 | port |
| shell-84 | Search | Ctrl+P | keyboard-shortcuts: Global Page Search Shortcut | src/lib/actions.ts | page-search | 1 | port |
| shell-85 | Commands | Ctrl+Shift+P opens search with `>`; again closes it | keyboard-shortcuts: Command mode shortcut | src/lib/actions.ts | command-palette | 1 | port |
| shell-86 | New note | Ctrl+N makes a note at once, no dialog | keyboard-shortcuts: Create Page Shortcut | src/lib/actions.ts | object-creation | 1 | port |
| shell-87 | Vault shortcuts | Ctrl+O opens the vault selector; Ctrl+Shift+O picks a folder to add | global-hotkeys: Add Vault Shortcut Registration; Vault Selector Shortcut Registration | src/lib/actions.ts | vault-open | 1 | port |
| shell-88 | Panel shortcuts | Ctrl+\\ page tree, Ctrl+Shift+\\ right panel (physical Backslash key) | keyboard-shortcuts: Page tree toggle shortcut; Right panel toggle shortcut | src/lib/actions.ts | sidebar-edge-reveal (page tree only) | 1 | port |
| shell-89 | Edit or preview | Ctrl+E; goes through the editor so the caret is kept. Also `i` or a double click from preview to edit, Esc back | keyboard-shortcuts: Edit and preview shortcut | src/lib/actions.ts | page-navigation, editor/write-mode | 2 | port |
| shell-90 | Preview keys | r rename, m move, Del or Backspace delete, j or Down scroll 100 px down, k or Up scroll 100 px up, smooth | keyboard-shortcuts: Preview Mode Page Operations | src/lib/actions.ts, +layout | editor/page-preview | 1 | port |
| shell-91 | SPARQL console | Ctrl+Shift+E opens and closes it, also over other dialogs | keyboard-shortcuts: SPARQL Console Shortcut | src/lib/actions.ts | sparql-console | 1 | port |
| shell-92 | Quit | Ctrl+Q opens the quit prompt | application-lifecycle: Secure Application Exit | src/lib/actions.ts | window-toolbar | 1 | port |
| shell-93 | Copy link | Copies a Markdown link to the open page; `Copy link failed: <error>` on failure | command-palette: Every action is listed | src/lib/action-host.ts | none | 1 | port |
| shell-94 | Reveal in tree | Shows the tree if hidden, opens the folders above and selects the row | command-palette: Every action is listed | src/lib/action-host.ts | none | 1 | port |

### 1.8 Search and command palette

| id | feature | exact behaviour | spec requirement | current source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| shell-95 | Three modes in one box | Objects, Text (prefix `?`), Commands (prefix `>`), with mode buttons. Switching keeps the typed text and puts the caret at the end. The command-palette spec names two modes; the code has three | command-palette: Command mode in page search; Command mode without a keyboard | src/lib/GlobalSearch.svelte, src/lib/command-mode.ts | page-search-history, vault-remove | 2 | port |
| shell-96 | Objects: what is listed | At most 15 openable objects of every type, once each. Temporary objects and the default view are left out. The type stands at the right for anything but a note | object-search (other area) | src/lib/search-results.ts | page-search | 2 | port |
| shell-97 | Objects: matching and order | Case ignored, `ё` equals `е`. Whole title, then start, then start of a word, then anywhere; ties by search history rank, then notes first, then title | object-search (other area) | src/lib/search-results.ts `searchHits` | page-search-history | 2 | port |
| shell-98 | Objects: empty query | Objects opened from search first, by history rank; then notes in vault order; then other objects by title. First row selected | search-history (other area) | src/lib/search-results.ts | page-search, page-search-history | 1 | port |
| shell-99 | Selection | Up/Down move and wrap, keep the row in view, reset to the first when the query changes. Enter or click opens | command-palette: Running an action | src/lib/GlobalSearch.svelte | page-search | 1 | port |
| shell-100 | Create from search | Ctrl+Enter opens the page with exactly that title (case ignored) or creates it. With no hit: `Nothing found matching "<q>"` and a button `Create page "<q>"`; Enter creates as well | object-search (other area) | src/lib/GlobalSearch.svelte | page-search | 2 | port |
| shell-101 | Text search | 150 ms after typing stops, at most 20 hits, only the newest answer counts. Hit: title, section, snippet with the query's words of two or more letters in bold. Spinner while busy; a note when only words were searched | full-text-search, hybrid-search (other area) | src/lib/GlobalSearch.svelte, src/lib/text-search.ts | page-search-history | 2 | port |
| shell-102 | Text search: other states | Empty: the history pages, or `Type to search the text of pages`. None: `No page says "<q>"`. Error: `Search failed: <error>` | full-text-search, hybrid-search (other area) | src/lib/GlobalSearch.svelte | page-search-history | 1 | port |
| shell-103 | Commands: matching and order | Substring of the label before substring of a synonym; within each, recently run first (memory only), then registry order. Only actions that apply now. `Show all commands` itself is hidden. None: `No commands match "<q>"` | command-palette: Action matching; Every action is listed | src/lib/command-mode.ts `commandResults` | command-palette | 2 | port |
| shell-104 | Run a command | Search closes first, then the action runs, so a dialog it opens stays. The row shows the hotkey | command-palette: Running an action | src/lib/command-mode.ts `runCommand` | command-palette | 1 | port |
| shell-105 | Search history | Opening a hit is recorded per vault. Command `Clear search history` empties it | search-history (other area) | src-tauri/src/search_history.rs | page-search-history | 1 | port |
| shell-106 | Opening while open | Ctrl+P, the search button and `Search pages` replace the query with the new prefill | command-palette: Open straight in command mode | src/lib/action-host.ts | command-palette | 1 | port |
| shell-107 | Closing and footer | Esc or a press on the backdrop closes without opening anything. Footer: `↑↓ to navigate`, `↵ to open` or `↵ to run`, `Ctrl + ↵ to create`, `? for text`, `> for commands`, `esc to close` | keyboard-shortcuts: Escape to Close | src/lib/GlobalSearch.svelte | page-search | 1 | port |

### 1.9 Dialogs

| id | feature | exact behaviour | spec requirement | current source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| shell-108 | One dialog at a time | Opening a dialog, search or menu closes the others. Model it as one `ActiveDialog` enum | application-lifecycle: Mutual Exclusivity of Actions | stores `closeAllDialogs` | keyboard-help | 2 | port |
| shell-109 | Dialog frame | At most 560 px wide and 80% of the height, 12 px corners, title row, scrolling body, footer with key hints and one primary button. Taller than the window: it scrolls and every button stays reachable | design-tokens: Compact dialog frame; One primary action per dialog | src/app.css `.dialog-modal` | vault-git-history-info | 2 | port |
| shell-110 | Confirmation dialog | At most 400 px, round warning icon, title, message, `Cancel` and a red confirm. Cancel is selected at first; Left/Right (Up/Down) switch, Enter presses the selected one, Esc and a press on the backdrop cancel. All other keys are swallowed. Confirm shows a busy label and is disabled while running | modal-confirmation-dialogs (all) | src/lib/ConfirmationDialog.svelte | window-toolbar, vault-remove | 3 | port |
| shell-111 | Tab in confirmations | With extra content (the list of temporary objects) Tab visits every button and Enter or Space presses the focused one. Without it the code swallows Tab, though application-lifecycle wants Tab. Allow Tab in both | application-lifecycle: Keyboard Navigable Dialogs | src/lib/ConfirmationDialog.svelte | agent-temporary-objects | 1 | port |
| shell-112 | Delete note | `Delete note?`, `This will permanently delete "<title>" and all its assets.`, `Delete` / `Deleting…`. The text is wrong: the object goes to the trash; the same text is used for every object type | modal-confirmation-dialogs: Delete confirmation parity | src/lib/DeletePageDialog.svelte | responsive-layout, editor/page-crud-editor | 1 | port |
| shell-113 | Delete view | `Delete view?`, `"<title>" goes to the trash. Its pages stay in the vault.`, `Delete` / `Deleting…` | object-creation (other area) | src/lib/DeleteViewDialog.svelte | object-creation | 1 | port |
| shell-114 | Discard temporary object | `Discard temporary object?`, `“<title>” is deleted at once. It was never in your vault, so it cannot be restored.`, `Discard` | temporary-objects (other area) | +layout, src/lib/temporary.ts | agent-temporary-objects | 1 | port |
| shell-115 | Remove vault from list | `Remove vault from list?` or `Remove N vaults from list?`; messages in section 3; at most 5 names, then `and N more`; `Remove` / `Removing…` | vault-management (other area) | src/lib/VaultRemoveDialog.svelte, src/lib/vault-remove.ts | vault-remove | 1 | port |
| shell-116 | Rename view or object | Headings `Rename View`, `Rename Attachment`...; field `Name`, text selected on open; Enter renames, Esc closes; empty: `name must not be empty`; same name just closes; `Rename` / `Renaming…`; errors stay in the dialog | object-creation, object-tree (other area) | src/lib/RenameObjectDialog.svelte | object-creation, object-tree | 1 | port |
| shell-117 | Vault selector | `Switch Vault`: rows with name, path shortened in the middle, ✓ on the open one, `folder missing`, ✕ to remove. Up/Down and j/k wrap, Home, End, Enter opens, Delete removes. Empty: `No vaults yet.` | vault-selector (other area) | +layout | vault-open, vault-remove | 2 | port |
| shell-118 | Vault selector footer | `New vault`, `Add vault` / `Adding…`, `Remove missing (N)` when some are missing, `Show folder`, add from git. Error: `Could not open the folder: <error>` | vault-selector (other area) | +layout | vault-remove, vault-storage | 1 | port |
| shell-119 | Add a vault | System folder picker starting at home; name is the last part of the path, or `New Vault`; then the vault opens | vault-management (other area) | stores `quickAddVault` | vault-storage | 1 | port |
| shell-120 | Keyboard shortcuts dialog | `Keyboard Shortcuts`, F1. Groups App actions, Navigation, Sidebar tree, Preview mode, Write mode; two columns from 720 px. Closes with Esc, F1, the close button or the backdrop. Footer `Press Esc to close`. Text in section 3 | hotkeys-help (all); shortcuts-help (all) | src/lib/KeyboardHelp.svelte | keyboard-help | 2 | port |
| shell-121 | About | Name, version (`(debug)` in debug builds), rows Version, Commit, Commit date, Build, Platform, Tauri, WebView, Daemon, Protocol, Config, Cache, Vault storage, License (`LGPL-3.0-or-later`). Replace Tauri and WebView with GTK and libadwaita versions | none | src/lib/AboutDialog.svelte, src/lib/vault-info.ts | vault-git-history-info | 1 | port (adapt) |
| shell-122 | Copy info in About | `Copy info`, then `Copied` for 1.5 s; copies `Cerbo <version>` and one `Label: value` line per row; `Copy failed: <error>` | none | src/lib/AboutDialog.svelte | none | 1 | port |

### 1.10 Quit

| id | feature | exact behaviour | spec requirement | current source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| shell-123 | Quit prompt | `Quit Application?`, `Are you sure you want to quit?`, `Cancel`, `Quit`. Only when quitting would lose something (temporary objects, a failed save), as the HIG asks; otherwise the app quits at once (decision of the user). Reached by the close button, Ctrl+Q, the ⋯ entry and the command | application-lifecycle: Secure Application Exit | src/lib/ExitConfirmation.svelte | window-toolbar | 2 | port |
| shell-124 | Quit steps | Save the open object (leave hooks), save UI settings, commit the open vault, save the window size, clear temporary objects, exit 0. Only the open vault is committed | application-lifecycle; vault-git (other area) | stores `quitApp`, src-tauri/src/lib.rs `app_exit` | vault-git-exit | 3 | port |
| shell-125 | Commit at exit | Only for git-backed vaults. `Committing the vault’s uncommitted changes…` while running; cannot be cancelled then. 10 s for the daemon plus 2 s grace | vault-git (other area) | src-tauri/src/git_commit.rs `git_exit_commit` | vault-git-exit | 2 | port |
| shell-126 | Commit failed at exit | The app stays: `Changes not committed` or `Commit not confirmed` with the reason, buttons `Cancel` and `Quit anyway` | vault-git (other area) | src/lib/ExitConfirmation.svelte | vault-git-exit | 2 | port |
| shell-127 | Unsaved temporary objects | The prompt lists them, of every vault, with kind, title and, for another vault, its name; each row has `Save to Vault` / `Saving…` / `Saved` and its own error | application-lifecycle: Quit lists unsaved temporary objects | src/lib/TemporaryQuitList.svelte | agent-temporary-objects | 2 | port |

### 1.11 History and links

| id | feature | exact behaviour | spec requirement | current source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| shell-128 | Steps | Every object opened in the main area is a step: pages and viewer objects, not views or attachments shown as files. Opening after going back drops the steps ahead; opening the current one again adds nothing | navigation-history: Every object opened in the main area is a history step | src/lib/nav-history.ts `pushStep` | page-navigation, canvas-viewer | 2 | port |
| shell-129 | Back and Forward | Alt+Left, Alt+Right, buttons, commands `Go back`, `Go forward`. A step reopens as its kind opens; steps whose object is gone, or is in another vault, are skipped. The history is not cleared when the vault changes | navigation-history: Back and Forward reopen a step as its kind opens; keyboard-shortcuts: Go Back Shortcut; Go Forward Shortcut | src/lib/nav-history.ts `nextStep`, stores | page-navigation, canvas-viewer | 2 | port |
| shell-130 | Next and previous object | Shift+J and Shift+K in preview: the next or previous visible tree row that can be opened, wrapping | keyboard-shortcuts: Sidebar Navigation Shortcuts | stores | page-navigation, attachment-viewers | 2 | port |
| shell-131 | Link given at launch | `cerbo-desktop <link>` opens the app and then the object | os-link-handler: Open a link given at launch | src-tauri/src/link_handler.rs, stores | none | 2 | port |
| shell-132 | Link to a running app | A second start with a link writes it to the first app's socket and exits. The first app raises its window and opens the object, in its vault if registered. A newer waiting link replaces an older one | os-link-handler: Hand a link to the running app | src-tauri/src/link_handler.rs | system-link | 3 | port |
| shell-133 | Bad links | Error toasts: `Cerbo cannot open the link <href>: it names no object of a vault.`, `The link points to a vault that is not registered here (<id>).`, `Nothing in this vault has the id <uuid>.` | os-link-handler | stores `openPendingSystemLink` | system-link | 1 | port |
| shell-134 | Dead temporary link | `This temporary object is gone: it was deleted when Cerbo closed.` | temporary-objects (other area) | src-tauri/src/temporary.rs `temporary_gone` | none | 1 | port |
| shell-135 | Web links | `http`, `https`, `mailto`, `tel`, `tg` open in the system's program. In edit mode only with Ctrl-click or middle click. Anything else is not opened | external-links (other area) | src/lib/link-guard.ts | editor/editor-links | 1 | port |
| shell-136 | Webview navigation guard | Stops the webview from leaving the app | none | src-tauri/src/navigation.rs | editor/editor-links | 1 | skip: webview only, a native window cannot navigate away |
| shell-137 | Link address popover | Hover or focus on a link shows its address in a small popover 6 px below (above without room), 8 px from the edges. Hides on leave, blur, Esc, scroll, press. Nothing for `#` and empty links | external-links (other area) | src/lib/link-preview.ts | none | 1 | port |

### 1.12 Fullscreen picture viewer

| id | feature | exact behaviour | spec requirement | current source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| shell-138 | Open | A click on a picture or drawn diagram in the preview, or an image attachment, opens it over the whole window. Not for a picture inside a link, nor a diagram that failed | visual-zoom: Open a picture or diagram fullscreen | src/lib/zoom/zoomable.ts | mermaid-preview, attachment-viewers | 2 | port |
| shell-139 | Fit and limits | Opens fitted with a 16 px margin, never enlarged; 10% to 1000%; resizing the window fits again; SVG is redrawn sharp at every size | visual-zoom: Zoom and pan | src/lib/zoom/zoom-math.ts | mermaid-preview | 2 | port |
| shell-140 | Zoom and pan | Wheel toward the pointer, factor `exp(-px * 0.002)`; pinch; drag pans; double click zooms 2x toward the point when fitted, else fits. Buttons and keys + (=), - (_), 0 fit, 1 actual size; one step is 1.25 | visual-zoom: Zoom and pan | src/lib/zoom/ZoomViewer.svelte | mermaid-preview | 2 | port |
| shell-141 | Close | Esc, the ✕ button, or a click (not a drag) on the empty area. The page stays in its mode. No other hotkey runs while it is open | visual-zoom: Close the fullscreen viewer | src/lib/zoom/ZoomViewer.svelte | mermaid-preview | 1 | port |
| shell-142 | Broken picture | `This picture cannot be shown.` | visual-zoom | src/lib/zoom/ZoomViewer.svelte | none | 1 | port |

### 1.13 Daemon link

| id | feature | exact behaviour | spec requirement | current source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| shell-143 | Connect and reconnect | A background thread connects, starts `cerboid` if absent, subscribes to events. On loss: wait 500 ms, doubling to 10 s, then again; a retry skips the wait. The app stays usable meanwhile | daemon-version-handover: Replace an older daemon | src-tauri/src/agent.rs `DaemonLink` | agent-panel | 3 | port |
| shell-144 | Older daemon replaced | A daemon with an older protocol is asked to exit, or ended with SIGTERM if too old to be asked, then a new one starts. The status area says `Restarted Cerbo's background service after an update` | daemon-version-handover: Replace an older daemon; Graceful exit on update; Daemon too old to be asked | core/src/rpc/launch.rs (done in core), src-tauri/src/agent.rs `HANDOVER_NOTE` | none | 1 | port |
| shell-145 | App older than the daemon | The daemon is left alone; the reason `this cerbo (protocol N) is older than the running cerboid (protocol M); update Cerbo` is shown as unavailable | daemon-version-handover: Older client never replaces a newer daemon | core/src/rpc/launch.rs `older_client_error` | none | 1 | port |
| shell-146 | Headless watching | `cerbo watch` in the CLI | background-sync: Headless watching | cli/ | none | 1 | skip: a CLI feature, the desktop has no part in it |

### 1.14 Phone-only behaviour

| id | feature | exact behaviour | spec requirement | current source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| shell-147 | Touch sizing | 44 px targets and a 52 px bar on coarse pointers; tap fallback for select lists | desktop-responsive-layout | src/lib/WindowToolbar.svelte (media query), src/lib/components/OptionSelect.svelte | phone runs of many specs | 1 | skip: phone and Android only |
| shell-148 | Mobile build limits | Zoom at most 150%, no hotkeys in tooltips | none | src/lib/platform.ts, src/lib/zoom.ts | none | 1 | skip: Android build only |

The narrow layout itself is *not* phone-only: it is what a small desktop window shows, so it is marked `port`.

## 2. Backend

All of `core` can be called directly from the new crate; there is no webview to cross. Use relm4 commands or worker threads for anything that touches disk or the daemon. Tauri commands take camelCase arguments; the names below are those.

### 2.1 Commands

| command (arguments) | behind it | note |
|---|---|---|
| `ui_settings_load()` | `cerbo_core::ui_settings::load_ui_settings` | `<config>/ui.toml` |
| `ui_settings_save(theme, fontSize, sidebarWidth, rightSidebarVisible, leftSidebarVisible, windowBounds, lastSparqlQuery, rightPanelTab, zoom)` | `load_ui_settings`, `merge_ui_settings`, `save_ui_settings` | An absent argument keeps the stored value; `zoom` is set apart from the merge |
| `ui_settings_set_collapsed_folders(vaultId, paths)` | `ui_settings::set_collapsed_folders` | |
| `ui_settings_set_active_view(vaultId, viewId)` | `ui_settings::set_active_view` | |
| `ui_tree_filter_get(vaultId)`, `ui_tree_filter_set(vaultId, types)` | `ui_settings::tree_hidden_types`, `set_tree_hidden_types` | Default hidden: `Attachment`, `Memory` |
| `window_bounds_load()`, `window_bounds_save(width, height)` | `src-tauri/src/window.rs` | The frontend does not call them; not needed |
| `state_load()` | core state in the cache dir | `activeVaultId` |
| `vault_list()`, `vault_set_active(vaultId)`, `vault_update_last_page(...)` | same names in `cerbo_core::vault` | |
| `vault_missing()`, `vault_remove(...)`, `vault_remove_missing()` | `cerbo_core::vault::missing_vaults` and the same names | |
| `vault_open(vaultId)` | see 2.3 | Opens storage and starts the watcher |
| `vault_migration_check`, `vault_fetch_check`, `vault_folder_check`, `vault_move_pending` | other area | The shell calls them in this order before `vault_open` |
| `vault_show_folder(...)` | system opener on the vault path | `Could not open <path>: <error>`. Native: `gtk::FileLauncher` |
| `object_types()` | `cerbo_core` `ObjectType::table()` | |
| `app_about()` | `src-tauri/src/info.rs` | See 2.3 |
| `app_exit()` | `window::save_size`, `cerbo_core::temporary::clear(cache_dir)`, `exit(0)` | |
| `link_take()` | `src-tauri/src/link_handler.rs` `PendingLink` | Takes the waiting link |
| `daemon_status()`, `daemon_retry()` | `DaemonLink::status`, `DaemonLink::retry` | |
| `git_status(vaultId)` | `null` unless `cerbo_core::git::is_git_backed(root)`, else `Call::GitStatus { vault }` | |
| `git_exit_commit(vaultId)` | `Call::GitCommit { vault, body: None, exit: true, expected: None, deadline_ms }` | See 2.3 |
| `temporary_list(...)` | `Call::TemporaryList { vault }` | |
| `temporary_save(...)`, `temporary_discard(...)` | `Call::TemporarySave { vault, object }`, `Call::TemporaryDiscard { vault, object }` | |
| `temporary_gone(uuid)` | `cerbo_core::temporary::was_temporary(cache_dir, uuid)` | |
| `search_history_read()`, `search_history_record(uuid)`, `search_history_clear()` | `cerbo_core::search_history` (`ranked(path, now)` and others) | File `<cache>/<vault id>/search-history.toml`; the id from `vault_identity::read` |
| `search_text_hybrid(query, limit)` | `core/src/semantic/hybrid.rs` | `{ hits: [{ uuid, title, score, matched, section?, snippet? }], note? }` |

Data the shell reads from other areas when a vault opens: `page_list`, `object_list`, `tree_layout`, `vault_objects_list`, `prefix_map_get`.

### 2.2 Events

In relm4 these become messages on a channel into the root component.

| event | payload | from |
|---|---|---|
| `link-open` | none; then call `link_take` | link socket thread |
| `agent-connection` | `ConnectionStatus { state: connecting / connected / unavailable, message?, daemon_version?, notice? }` | `DaemonLink` |
| `agent-event` | `cerbo_core::rpc::Event`: `Session`, `ApprovalRequested`, `ApprovalResolved`, `TemporaryChanged`, `Resync` | `DaemonLink` |
| `git-event` | `Event::RemoteAhead`, `Event::SyncConflict` | `DaemonLink` |
| `guide-warning` | list of strings | `off_main_reporting` |
| `semantic-index-ready`, `page-file-changed`, `vault-objects-changed { vaultId }` | | watcher in `src-tauri/src/index.rs`; owned by another area, the shell refreshes its lists, badges and git status on them |

### 2.3 Logic that is not in core and must be ported

Prefer moving code without Tauri types into the new crate's own modules; `core` stays as it is.

**Daemon link** — `src-tauri/src/agent.rs`, about 340 lines (30-370). Tauri appears only in `for_app` (dirs and emit), so replace that function.

```rust
pub fn spawn(paths: DaemonPaths, connect: Connector, sink: Sink, timing: Timing) -> Self
pub fn status(&self) -> ConnectionStatus
pub fn show_remote_changes(&self)
pub fn retry(&self)
pub fn connect_fresh(&self) -> Result<Client, RpcError>
pub fn call(&self, call: Call) -> Result<Value, RpcError>
```

- `Connector` calls `connect_or_replace(paths, ClientKind::App, Some("cerbo-desktop"), None)`; when `handover` is set it leaves `HANDOVER_NOTE` for the next `connected` status.
- Event thread: status `connecting`; connect; `Call::Subscribe { vault: None, remote_changes }`; pump events with a 2 s tick. On failure clear the pool, status `unavailable(reason)`, wait (500 ms, doubled, at most 10 s), or until `retry`, which also resets the wait. An unchanged status is not sent again.
- `call` takes an idle client from the pool or connects. The client goes back unless the transport failed: code `CODE_CLIENT_TIMEOUT`, a message starting with `send:`, or `the daemon closed the connection`.
- `show_remote_changes` must be called only once the UI can show such a notice: the daemon counts a remote head as announced when it reaches a client that asked.
- `call` blocks: never on the GTK main thread.

**Link hand-over** — `src-tauri/src/link_handler.rs`, 161 lines.

```rust
hand_off(cache_dir, link) -> bool          // before GTK starts; true: exit now
listen(cache_dir, on_link) -> Result<bool> // false: another app already listens
```

Socket `<cache>/desktop-links.sock`; the protocol is one line holding the link, with CR and LF removed. A socket nobody answers on is stale: remove it and listen. If listening fails, only print a warning. On a link: store it (newest wins), raise the window, tell the UI. The Tauri app uses the same socket, so whichever of the two apps started first gets the links while both exist.

**Window size** — `src-tauri/src/window.rs`, about 100 lines.

```rust
restorable(bounds) -> Option<LogicalSize>
savable(physical: (u32, u32), scale: f64, maximized: bool, minimized: bool) -> Option<WindowBounds>
```

GTK reports logical px, so the scale handling goes away. Stored through `merge_ui_settings`.

**Commit at exit** — `src-tauri/src/git_commit.rs`, about 60 of 350 lines (121-180, `exit_commit`). Budget 10 s (`EXIT_BUDGET`), then 2 s grace (`EXIT_GRACE`). Own thread and `connect_fresh`, so no pooled call can block it. Answers `{"committed": false}` for a vault without git. Errors:

- code `CODE_TIMED_OUT`: `the commit did not start within N seconds; the changes are not committed`
- code `commit_unknown`: `the commit did not finish within N seconds and may still complete`

**Opening a vault** — `src-tauri/src/lib.rs` `vault_open`: path of the vault (`vault_open: vault not found: <id>`), `layout::require_vault`, `guide::refresh_on_open`, `layout_migration::move_flat_tree_file`, `ontology::migrate_storage`, `vault_import::finish_interrupted_import`, set it active in the process, `index::start_watcher`. The asset scope step is webview only.

**Process context** — `src-tauri/src/lib.rs`: `get_context` is `CoreContext::new()`, `migration::migrate_if_needed`, then default files if absent. `AppPresence` holds `cerbo_core::app_lock::AppLock::shared(&cache_dir)` for the life of the app; without it another app would clear this app's temporary objects. `off_main_reporting` wraps work in `cerbo_core::guide::collecting_warnings`.

**About data** — `src-tauri/src/info.rs`: name, version (`CERBO_VERSION`), git revision and date, profile, OS and architecture, `rpc::PROTOCOL_VERSION`, daemon status, config, cache and `cerbo_core::storage::storage_dir`. The build variables come from `emit_version()` in `build-support/version.rs`; call it from the new crate's `build.rs`.

**System notifications** — `src-tauri/src/remote_notification.rs`, 121 lines: one notification per vault, updated in place and withdrawn. `gio::Notification` with the vault id as its id does the same. Owned by the git area.

**TypeScript logic without a Rust twin**, all pure, with vitest cases to port as unit tests:

| file | size | what |
|---|---|---|
| `src/lib/actions.ts` | 790 | Registry, hotkey matching and text; section 3.1 |
| `src/lib/action-host.ts` | 211 | Binding to state, dispatch and gating |
| `src/lib/layout.ts` | 117 | Width classes, panel transitions, widths; below |
| `src/lib/nav-history.ts` | 31 | History; below |
| `src/lib/search-results.ts` | 136 | Object ranking; below |
| `src/lib/command-mode.ts` | 119 | Modes and command ranking; below |
| `src/lib/git-status.ts` | 137 | Indicator text; section 3.2 |
| `src/lib/toolbar.ts` | 62 | Tooltip, title, narrow ⋯ entries |
| `src/lib/zoom/zoom-math.ts` | 62 | Viewer maths; below |
| `src/lib/zoom.ts`, `right-panels.ts`, `panel-subject.ts`, `vault-remove.ts`, `temporary.ts`, `vault-info.ts`, `text-search.ts` | small | Behaviour in section 1, text in section 3 |

### 2.4 Algorithms

Docked widths (`dockedWidths(window, tree, right)`; 0 means not docked, and a window of 0 changes nothing):

```text
room = window - 360
if tree + right > room and right > 0: right = max(min(right, 250), room - tree)
if tree + right > room and tree  > 0: tree  = max(min(tree, 200),  room - right)
```

While dragging: `max(min, min(max, window - other - 360))`, with max 600 for the tree and `max(600, window / 2)` for the right panel.

Panel toggle: a docked panel (wide: both; medium: the tree) flips its stored flag, closes any overlay and is saved. Otherwise the overlay becomes this panel, or none if it was already this one, and nothing is saved. Entering another width class closes the overlay.

History: `push(uuid)` cuts the list after the current index, then appends unless the last entry equals `uuid`. `next(dir)` walks from the current index until an object that can be opened, else nothing.

Title match (both sides lower-cased, `ё` read as `е`): 0 equal, 1 starts with, 2 found after white space, punctuation or a symbol, 3 found elsewhere, none otherwise. Sort by tier, history rank descending, notes first, title. A better tier always beats history.

Command match: an empty term matches all with rank 2; label contains it, 2; a synonym contains it, 1. Sort by rank descending, recency, registry order. Mode switch: strip the current prefix and following spaces, then add the new one.

Viewer: `fit = min(1, (stage.w - 32) / w, (stage.h - 32) / h)`, centred. Zoom about a point: `k = new / old`, `x = at.x - (at.x - x) * k`, the same for y. Scale is clamped to 0.1 to 10. A wheel "line" is 16 px, a "page" 400 px. A press that moves more than 2 px is a drag, not a click.

## 3. Strings

E2e tests rely on these. Today's `data-testid` values are listed in 3.5; use them as widget names in the port.

### 3.1 Action registry, in order

Conditions: *vault* a vault is open; *git* it is git-backed; *page* a page is open; *preview* preview mode with focus outside text fields. "over" marks actions that also run over an open dialog.

| id | label | hotkey | condition | synonyms |
|---|---|---|---|---|
| `search.pages` | Search pages | Ctrl+P | | find, open page, go to |
| `search.commands` | Show all commands | Ctrl+Shift+P, over | not listed in the palette | command palette |
| `search.clearHistory` | Clear search history | | vault | forget recent, recent pages |
| `vault.switch` | Switch vault | Ctrl+O | | open vault, vault selector |
| `vault.add` | Add vault | Ctrl+Shift+O | | new vault, register vault |
| `vault.new` | New vault | | | create vault, vault storage, empty vault |
| `vault.clone` | Add vault from git | | | clone, git clone, repository, remote, forge, new vault |
| `vault.info` | Vault info | | vault | size, disk, statistics, stats, path, git, commits, objects |
| `vault.showFolder` | Open vault in file manager | | vault | show folder, show vault folder, reveal, open folder, vault path, vault storage, where |
| `vault.remove` | Remove vault from list | | vault; destructive | delete vault, forget vault, unregister, remove vault, close vault |
| `vault.import` | Import vault… | | | obsidian, tolaria, import notes, import obsidian vault |
| `panel.left` | Hide page tree / Show page tree | Ctrl+\\ | | page tree, sidebar, left panel, toggle |
| `panel.right` | Hide right panel / Show right panel | Ctrl+Shift+\\ | | right panel, backlinks, similar, attachments, files, toggle |
| `panel.right.attachments`, `.links`, `.outline`, `.agent`, `.history` | Show Attachments, Show Links, Show Outline, Show Agent, Show History | Ctrl+Alt+1 to 5 | the open object has the tab | right panel, tab, the tab's label |
| `page.mode` | Switch to preview / Switch to edit | Ctrl+E | page or editable viewer | edit, preview, read, mode, toggle |
| `nav.back` | Go back | Alt+← | a step back; not in text fields | history, previous |
| `nav.forward` | Go forward | Alt+→ | a step ahead; not in text fields | history, next |
| `nav.next` | Next page | Shift+J | page; key in preview | down |
| `nav.prev` | Previous page | Shift+K | page; key in preview | up |
| `page.new` | New note | Ctrl+N, over | vault | create note, add note, new page, create page, add page |
| `page.rename` | Rename note | r | page; key in preview | title, rename page |
| `page.move` | Move note | m | page; key in preview | folder, path, move page |
| `page.copyLink` | Copy link | | page | copy page link, clipboard, reference |
| `page.reveal` | Reveal in tree | | page | show in tree, locate, sidebar |
| `page.delete` | Delete note | Del, Backspace | page; key in preview; destructive | remove, trash, delete page |
| `folder.new` | New folder | | vault | create folder, add folder, directory |
| `object.new.view`, `.database`, `.canvas` | New view, New database, New canvas | | vault | create X, add X |
| `view.rename` | Rename view | | own view active | view title, sidebar view |
| `view.delete` | Delete view | | own view active | remove view, sidebar view |
| `theme.toggle` | Light theme / Dark theme | Ctrl+T, over | | theme, dark, light, appearance, color |
| `view.zoomIn` | Zoom in (N%) | Ctrl+Shift+=, over | | zoom, scale, bigger, enlarge, larger, interface size |
| `view.zoomOut` | Zoom out (N%) | Ctrl+Shift+-, over | | zoom, scale, smaller, shrink, interface size |
| `view.zoomReset` | Reset zoom (100%) | Ctrl+Shift+0, over | | zoom, scale, actual size, default size, 100% |
| `sparql.console` | SPARQL console | Ctrl+Shift+E, over | | query, graph, rdf |
| `git.commit` | Commit changes | | git | git, commit, save version, record changes |
| `git.sync` | Sync with remote | | git | git, sync, pull, push, fetch, merge, remote |
| `git.credentials` | Git credentials | | | git, token, logout, sign out, forget, password, remote |
| `git.identity` | Git name and email | | | git, author, identity, user name, email, commit author |
| `help.shortcuts` | Keyboard shortcuts | F1, over | | help, hotkeys, keys |
| `app.about` | About Cerbo | | | version, about, build, commit, git hash |
| `app.quit` | Quit | Ctrl+Q | | exit, close, quit cerbo |

Hotkey text uses `Ctrl`, `Alt`, `Shift`, `←`, `→`, `↑`, `↓`, `Del`, `\`, `+`, `-`, `Esc`, joined by `+`.

### 3.2 Git status tooltip

Parts joined by `, `: `Git: no changes to commit`, `Git: 1 change to commit` or `Git: 137 changes to commit`; `on <branch>`; with a remote either `not on the remote yet`, or `N to push` and `N to pull`, or `up to date with the remote`; then `last fetch <ago>`; without a remote `no remote`. `<ago>`: `never`, `just now` (under 60 s), `N min ago`, `N h ago`, `1 day ago`, `N days ago`.

### 3.3 Dialog text

Quit prompt:

- `Quit Application?`, `Are you sure you want to quit?`, `Cancel`, `Quit`, `Quitting…`
- `Committing the vault’s uncommitted changes…`
- `Changes not committed`: `Cerbo could not commit the vault’s changes: <error>. They stay uncommitted in the vault.`
- `Commit not confirmed`: `Cerbo could not confirm the commit of the vault’s changes: <error>. Cancel to see the vault’s git status before quitting.`
- `Quit anyway`
- `One temporary object was not saved and will be deleted:` or `N temporary objects were not saved and will be deleted:`; rows `<title>`, `<kind>`, ` · <vault>`; `Save to Vault`, `Saving…`, `Saved`

Remove a vault from the list:

- One: `"<name>" will be removed from Cerbo's list. Its files stay in <path>; Add vault brings it back.`
- One, missing: `"<name>" will be removed from Cerbo's list. Its folder <path> no longer exists.`
- Several: `These vaults will be removed from Cerbo's list: "<a>", "<b>". Their files stay where they are.`
- Several, all missing: `These vaults' folders no longer exist; they will be removed from Cerbo's list: "<a>", "<b>".`
- The ✕ of a row has the tooltip `Remove <name> from the list (files stay)`.

Search placeholders: `Search pages, databases, files...`, `Search the text of pages...`, `Run a command...`. The input is named `Search objects` to assistive technology in Objects mode.

About: daemon row `connected, v<version>`, `connecting…` or `unavailable: <reason>`; an unknown commit is `unknown`; buttons `Copy info`, `Copied`, `Close`.

### 3.4 Keyboard help

| group | rows (key: text) |
|---|---|
| App actions | Ctrl+P: Open page search. Ctrl+Shift+P: Search commands (command mode). Ctrl+N: Create new note. Ctrl+E: Switch between edit and preview. Ctrl+\\: Show or hide the page tree. Ctrl+Shift+\\: Show or hide the right panel. Ctrl+Alt+1 to 5: Show X (hide the right panel if already shown). Ctrl+T: Toggle light/dark theme. Ctrl+Shift+=: Enlarge the interface (up to 200%). Ctrl+Shift+-: Shrink the interface (down to 50%). Ctrl+Shift+0: Reset the interface zoom to 100%. Ctrl+O: Open vault selector. Ctrl+Shift+O: Add vault. Ctrl+Shift+E: SPARQL console. Ctrl+Q: Quit application. F1: Show this help. Esc: Close active dialog or modal |
| Navigation | Alt+←: Go back in history. Alt+→: Go forward in history. J: Next page (Vim-style). K: Previous page (Vim-style). Tab: Cycle pages in sidebar |
| Sidebar tree | j or ↓: Next row. k or ↑: Previous row. h or ←: Collapse folder, or go to its parent. l or →: Expand folder, or step into it. Enter: Open object / toggle folder. Alt+↑: Move row up (also Alt k). Alt+↓: Move row down (also Alt j). m: Move object / rename folder. r: Rename object or folder. Del or Backspace: Delete object (in a view: remove the row) |
| Preview mode | j: Scroll down. k: Scroll up. i: Start writing (also Ctrl I, or a double click). r: Rename current note. m: Move current note to a folder. Del: Delete current note |
| Write mode | Ctrl+B: Bold. Ctrl+I: Italic. Esc: Back to preview |

J and K in Navigation mean the capital letters: Shift+J and Shift+K.

### 3.5 Test names to keep

- Toolbar: `window-toolbar`, `toolbar-vault`, `toolbar-left-panel`, `toolbar-new`, `toolbar-back`, `toolbar-forward`, `toolbar-search`, `toolbar-right-panel`, `toolbar-more`, `toolbar-save-dot`, `toolbar-close`, `git-status`, `git-status-count`
- Layout: `overlay-backdrop`, `tree-drawer`, `drawer-vault`, `drawer-new`, `right-panel-overlay`, `right-panel-sheet`, `floating-mode` (with `data-mode`)
- Right panel: `right-sidebar-panel`, `right-tabs`, `right-tab-<id>`, `right-tab-badge-<id>`, `right-panel-<id>`; ids `attachments`, `links`, `outline`, `agent`, `history`
- Search: `search-mode-pages`, `search-mode-text`, `search-mode-commands`, `search-text-busy`, `search-text-note`, `search-result-section`, `search-result-snippet`, `search-result-type`. Found by CSS class today, so they need names: the box (`.search-modal`), input (`.search-input`), row (`.result-item`, `.selected`), row title (`.result-title`), create button (`.create-page-btn`), backdrop (`.modal-backdrop`)
- Vaults: `vault-row`, `vault-missing`, `vault-remove`, `vault-selector-new`, `vault-selector-clone`, `vault-selector-remove-missing`, `vault-selector-show-folder`, `empty-new-vault`, `empty-clone-vault`
- Temporary and move: `temporary-bar`, `temporary-save`, `temporary-discard`, `quit-temporary`, `quit-temporary-note`, `quit-temporary-row`, `quit-temporary-save`, `quit-temporary-saved`, `move-pending`, `move-pending-from`, `move-pending-to`, `move-pending-error`, `move-pending-finish`
- Dialogs: `about-dialog`, `about-version-line`, `about-<label>`, `about-copy`, `<prefix>-dialog`, `<prefix>-input`, `<prefix>-confirm` for renames. Confirmation buttons get their names from the caller
- Viewer: `zoom-viewer`, `zoom-stage`, `zoom-content`, `zoom-out`, `zoom-percent`, `zoom-in`, `zoom-fit`, `zoom-actual`, `zoom-close`; popover `link-href-popover`

## 4. Look

| token | light | dark |
|---|---|---|
| background / text | #ffffff / #1a1a1a | #0f1117 / #e8eaed |
| editor background | #ffffff | #000000 |
| border | #e2e8f0 | #2d3748 |
| sidebar and toolbar background | #f8fafc | #161b22 |
| accent (selected, highlighted) / hover | #f1f5f9 / #e2e8f0 | #1e2535 / #252d3d |
| primary / hover / text on it | #3b82f6 / #2563eb / #ffffff | #60a5fa / #93c5fd / #0f1117 |
| link | #2563eb | #93c5fd |
| danger | #dc2626 | #f87171 |
| muted text | #64748b | #94a3b8 |
| temporary: background, bar, border, text | #fffbeb, #fef3c7, #fcd34d, #92400e | #1a1508, #2b210a, #713f12, #fcd34d |
| agent context: indigo | #6366f1 | #818cf8 |
| violet | #8b5cf6 | #a78bfa |
| sky | #0ea5e9 | #38bdf8 |
| emerald | #10b981 | #34d399 |
| amber | #d97706 | #fbbf24 |
| pink | #db2777 | #f472b6 |
| other | #64748b | #94a3b8 |
| filling | #d97706 (text #b45309) | #fbbf24 |

Radius 6 px, dialogs 12 px. Controls 32 px, small 28 px. Focus ring 2 px of primary at 35%. Font Inter, 15 px. Backdrop black at 40% for confirmations, 30% for drawers. Confirmation: destructive button #dc2626, selected #b91c1c with a 2 px primary outline at 2 px distance; icon circle 3.5rem, #fee2e2 with #dc2626. The spec asks for 20 px dialog padding; the CSS body has 1rem.

## 5. E2e scenarios to carry over

The names are the current test titles or their short form. "phone" runs become runs in a 390x640 window; on the desktop they test the narrow layout.

`empty/empty-state.e2e.ts`
- With no vault, the welcome text and its buttons show

`vault-open.e2e.ts`
- The app opens the seeded vault
- It lists the vault's pages
- The selector shows the vault's path
- Two vaults with the same name are told apart; a long path is shortened in the middle

`window-toolbar.e2e.ts`
- Every toolbar control has an accessible name
- The bar has no path or title; controls stand in order
- Search is an icon at most 48 px wide
- ⋯ lists page entries first and no git sync; rename works from it
- The floating mode button sits bottom right and flips the mode
- The save dot appears on an edit and goes after the save
- Panel toggles show their pressed state
- The theme entry flips its label and the theme
- The quit prompt opens from ⋯ and from the close button

`window-size.e2e.ts`
- A close from the window manager saves the size (900x650)
- The next start uses the stored size (1200x760)

`interface-zoom.e2e.ts`
- Zoom in twice (110%, 125%), back, reset
- ⋯ names the next levels: `Zoom in (125%)`, `Zoom out (90%)`

`keyboard-help.e2e.ts` (7 tests)
- F1 opens help and it lists the five groups in order
- It shows the registry's hotkeys for app actions and navigation
- Esc closes it
- F1 closes it
- Its close button closes it
- A press on the backdrop closes it, a press inside does not
- It opens from command mode

`command-palette.e2e.ts` (3 tests)
- Ctrl+Shift+P opens search with `>` typed; the second press closes it
- Typing `>` in search switches to commands, removing it switches back
- `>folder` and Enter runs `New folder`, with the focus in its dialog

`page-search.e2e.ts`
- Opens empty with every page listed, first row selected
- Filters by title, case ignored
- Arrow keys wrap; Enter opens
- A click opens
- No match shows the Create button, which creates the page
- Ctrl+Enter creates, or opens the page with that title
- A press on the backdrop closes without opening

`page-search-history.e2e.ts`
- The start of a title comes before a match inside it
- `ё` is found by `е`
- The box opens on pages opened from search, most often first
- `Clear search history` forgets them
- Text mode finds a page by its text, with section and snippet
- It says when only words were searched
- Mode buttons keep the text
- phone: mode buttons and hits are reachable

`vault-remove.e2e.ts`
- A vault without its folder is marked and can be removed with the others missing
- One vault is removed after asking; its files stay
- Every missing vault is removed at once
- Command mode opens from ⋯ and switches back to pages without typing
- phone: the same from the toolbar; the confirmation's buttons are reachable

`responsive-layout.e2e.ts`
- Medium: no docked right panel; the floating one keeps the editor's width
- Narrow: full-width editor and the reduced toolbar
- Picking an object closes the drawer
- The view switcher in the drawer stays on screen
- Esc, the toggle and a press outside close an overlay without editing
- Delete from ⋯ asks; targets are at least 32 px
- The sheet has five tabs and closes the drawer
- Back to wide docks the panels again

`sidebar-edge-reveal.e2e.ts`
- The left edge reveals the hidden tree and hides it, the editor does not move
- Nothing changes while the tree is docked
- Not in the narrow layout

`right-panel-tabs.e2e.ts`
- The strip shows its icons in order, named, with hotkey tooltips
- Starts on Links; only the selected sub-panel shows
- A click switches
- Links holds Backlinks, Outgoing links and Similar notes
- The tab stays when another page opens, and after a restart
- The hotkey opens, switches and hides
- A hidden tab sends no requests; backlinks load once per page
- No badge without attachments; the count shows while Links is selected and goes on the next page
- The Agent tab carries its status in badge and name
- Scroll positions are kept when switching tabs
- Narrow sheet: same strip, same tab
- (Outline contents: other area)

`page-navigation.e2e.ts`
- Ctrl+E switches the mode
- Back and Forward; Forward is dropped after a new page
- `Go back` and `Go forward` from the palette
- Shift+J and Shift+K wrap
- None of them while typing

`canvas-viewer.e2e.ts`
- Back to a page and forward to the canvas

`attachment-viewers.e2e.ts`
- The window title names the open object
- An image opens fullscreen
- Shift+J and Shift+K step onto attachments

`mermaid-preview.e2e.ts`
- A diagram opens fullscreen and zooms
- Esc closes and the page stays in preview
- phone: the buttons are on screen

`system-link.e2e.ts`
- A handed-over absolute link opens its object
- A local link does too
- A link that names no object shows a toast with `cannot open the link`
- All of it in the narrow window as well

`vault-git-exit.e2e.ts`
- The commit fails without a git identity (`no commit identity`): Cancel keeps the app open
- Quit commits with the trailer `Cerbo-Trigger: exit`

`agent-temporary-objects.e2e.ts`
- The bar and the tinted background show
- Save to Vault keeps the uuid; Discard asks and goes back to what was open
- Quit lists unsaved objects, with Cancel and Quit in reach in a small window
- Tab reaches every button of the prompt; Esc closes it
- One saved from the prompt is there after the restart, the other is gone

`vault-git-commit.e2e.ts`
- The indicator shows the changes and how the branch stands; a click opens the dialog

`vault-git-history-info.e2e.ts`
- About shows the version and commit of the build
- Dialogs fit a small window, and their buttons are reachable when they are taller than it

`object-creation.e2e.ts`
- The New menu lists its kinds in order; Ctrl+N makes a page and nothing else

`sparql-console.e2e.ts`
- Ctrl+Shift+E opens and closes the console

`editor/editor-links.e2e.ts`
- Not needed as it is: it checks that the webview stays in the app. Replace it with "Ctrl-click opens the system's program"

New scenarios for rows without coverage:
- Error toast hides after 5 s and with Dismiss
- A hotkey works with a Russian keyboard layout
- `cerbo-desktop <link>` as the first start opens the object
- Confirmation keys: Cancel first, arrows, Enter, Esc; no hotkey runs behind it
- Panel widths: the tree's width survives a restart
- An older daemon is replaced and the status area says so

### 5.1 How the suite is isolated today

`e2e/session.ts` (545 lines) gives each spec file its own temporary config, cache and data folders and its own copy of the fixture vault, started through a wrapper script. It finds the daemon beside the desktop binary, else `result-cerboid`, else a cargo build, and uses the scripted agent `cerbo-fake-agent`. None of it depends on the webview: keep it, and replace only the driver, `tauri-driver` with WebKitWebDriver.

## 6. Where spec and code differ

| topic | spec | code | suggestion |
|---|---|---|---|
| Toolbar order | No Vault history or Trash | Both are there | Follow the code, fix the spec |
| Search tooltip | `Search pages or > command` | `Search pages (Ctrl+P)` | Follow the code |
| ⋯ labels | Rename, Move, Delete, Git sign-in | Rename note, Move note, Delete note, Git credentials | Follow the code; e2e uses it |
| Search modes | Pages and Commands | Objects, Text, Commands | Follow the code |
| Right panel | Four tabs | Five, with History | Follow the code |
| System theme | A choice that follows the desktop | Not offered, and lost at the next save | Follow the spec |
| Tab in confirmations | Yes in application-lifecycle; not named in modal-confirmation-dialogs | Only with extra content | Allow it always |
| ✕ buttons | Only the close button has one | Also in the vault row and the picture viewer | Follow the code |
| Dialog padding | 20 px | 1rem in the body | Either |
| Smallest size | 360x480 | A stored size down to 320x240 is accepted | Use 360x480 for both |
| Delete text | Goes to the trash | Says "permanently delete" | Correct the text, and the test with it |
| Version | none | `--version` prints 0.1.0 | Print the real version |

## 7. Hard parts and how to do them

1. **Hotkeys.** `gtk::Shortcut` and application accelerators cannot say "this scope, except over a dialog", nor fall back to the physical key in the way needed here. Make the registry a plain Rust table with unit tests, and dispatch from one `gtk::EventControllerKey` in the capture phase on the window. Compare the lower-cased keyval first. If it is not a Latin letter, look the hardware keycode up in the display's keymap for a group that gives one (`Display::map_keycode`). Compare zoom and backslash keys by keycode. Decide the scope from the active dialog and the type of the focused widget. Popovers are surfaces of their own, so check that keys pressed in an open menu reach the controller, or add it there too.

2. **Zoom of the whole interface.** GTK has no page zoom. Set `gtk-xft-dpi` on `gtk::Settings` to the base value times the zoom: that scales text and every length in `pt`, `em` or `rem`, not `px`. So write the app's CSS in `rem`, build the few `px` values (bar height, icon sizes, panel widths) from the zoom when loading the provider, and set `pixel-size` on icons from the same value. Divide the window width by the zoom before the width class is chosen. Canvas, picture viewer and custom drawing read the zoom themselves. Keep it in one `Scale` type from the first widget on; adding it later touches everything.

3. **Three layouts.** `AdwOverlaySplitView`, `AdwBreakpoint` and `AdwBottomSheet` each cover a part, but not the order in which panels give way, nor peeking. Use one custom container that holds tree, main area and right panel, with a small layout manager that runs `dockedWidths`, and a `gtk::Overlay` for floating panels. Move each panel between the docked and floating place without building it again, or the tree loses its scroll and the agent chat its state. Animate with `AdwTimedAnimation`. Port `layout.ts` with its tests first.

4. **Pressing outside an overlay.** The press must close it and not reach the editor. A backdrop widget under the panel that claims the click does this; a `gtk::Popover` with autohide does it for menus.

5. **Peeking at the tree.** A capture-phase `gtk::EventControllerMotion` on the window; show at x of 8 or less, hide past the panel's right edge. Skip events from touch devices. When the window is not maximized, the outer pixels belong to the resize handles, so test it at the real edge.

6. **Header bar.** `adw::ApplicationWindow` gives corners, shadow and resizing. Put the toolbar in a `gtk::WindowHandle` for dragging and the double click (the desktop's own setting then decides what a double click does; usually maximize). Use an ordinary button for close; do not use `gtk::HeaderBar`, whose window buttons follow the system's setting.

7. **Dialogs.** Keep them inside the window: one `gtk::Overlay` layer with a backdrop, driven by one `ActiveDialog` enum in the root model. That gives one dialog at a time, the backdrop press and the swallowed keys for free. `AdwDialog` is close and handles focus and small windows itself, but it brings its own header, stacking and Esc handling. The confirmation has exact key rules (Cancel first, arrows, all other keys swallowed) that `AdwAlertDialog` does not promise; build it once. Set the accessible role and move focus in and out by hand.

8. **Leaving.** The exit is asynchronous: save, commit for up to 12 s, clear, quit. Handle `close-request` by returning `Propagation::Stop`, run the steps as a relm4 command, then destroy the window. A second close request while committing must not start it again. A logout may end the process earlier; temporary objects are cleared at the next start anyway.

9. **Raising the window for a link.** On Wayland a window may only raise itself with an activation token. The second process gets one in `XDG_ACTIVATION_TOKEN` from the launcher. It can send it as a second line on the socket: the Tauri app's listener reads only the first line, so an old listener should simply ignore it, and an old sender leaves it out (treat it as optional). Without a token the desktop only marks the window as wanting attention; the object still opens.

10. **Picture viewer.** A custom widget: `snapshot` with translate and scale for textures, `gtk::GestureZoom`, `GestureDrag` and `EventControllerScroll`. SVG must be drawn again at the target size (librsvg), off the main thread, showing the scaled old texture until it is ready; limit the texture size at 1000%. Mermaid is JavaScript: the preview's owner must choose a way to draw it, and the viewer needs only its SVG and natural size.

11. **Theme.** `AdwStyleManager::set_color_scheme` with `ForceLight`, `ForceDark` or `Default` for system. Load the tokens of section 4 as named colours, override libadwaita's own (`accent_bg_color`, `window_bg_color`, `sidebar_bg_color`...), and reload the provider on `notify::dark`. The source view needs its own style scheme for each theme.

12. **Icons.** Bundle the used Lucide icons as symbolic SVG in a GResource. Lucide draws with strokes; GTK recolours symbolic icons by fill. Convert strokes to paths at build time, or check that the GTK version in use recolours strokes. Lucide has its own licence (ISC), so ship its text.

13. **Threads.** Core and daemon calls block. Give each a relm4 command or a worker, and carry a generation number so that an old answer (text search, git status, a vault since closed) is dropped.

14. **E2e driver.** WebDriver cannot see GTK widgets. Two ways:
    - *AT-SPI*: tests what assistive technology sees, needs an accessibility bus in the test session, and gives no stable ids unless the GTK version exposes them; reading editor text and geometry is slow.
    - *A test socket in the app*, only behind a cargo feature or an environment variable: find by widget name, read text, state and bounds, click, type, resize, screenshot.

    Recommended: the socket, with widget names equal to today's test ids, plus a few AT-SPI checks for accessible names. Send keys and clicks through the real event path (`xdotool` on Xvfb, or a headless Wayland compositor) wherever hotkeys and focus are the point, or the tests will pass while the keyboard does not work. The specs can stay in TypeScript with `e2e/session.ts`, behind an adapter for the `$`, `keys` and `waitUntil` they use, but those that run `browser.execute` with DOM code must be rewritten.

## 8. Open questions

1. Should closing from the window manager (Alt+F4) show the quit prompt and commit, as the close button does? Today it does neither, and `window-size.e2e.ts` relies on it. The document marks the current behaviour as the one to port.
2. What are the names of the crate and binary, and does it replace `cerbo-desktop` as the handler of `cerbo:` links, or live beside it for a while? Both apps share the link socket, `ui.toml` and the app lock.
3. Which e2e driver (7.14)?
4. Is `System` offered as a theme in the interface, or only honoured in the file?
5. Is the widget showcase part of the 90%, or later work?
6. Should the right panel's width be saved? It needs a field in `UiSettings`, and core was to stay as it is.
7. Is the activation token for links wanted (7.9)? It adds an optional second line to the socket protocol shared with the Tauri app.
