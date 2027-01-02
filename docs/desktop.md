# Desktop app

`cerbo-tauri` is a Tauri 2 app with a Svelte 5 frontend and the CodeMirror
Markdown editor. It opens the vaults registered with `cerbo vault add` (or from
its own vault selector) and edits the same vault files the CLI uses. A vault
still in the old `.cerbo/` layout opens a migration dialog first. For a vault in
a folder of its own with no git repository, the dialog also offers "Create
repository and migrate": the old layout is committed first and the migration
after, as `cerbo migrate --git` does.

## Layout

- **Left sidebar**: every object of the open vault except views (pages,
  databases, canvases, ontologies, attachments, memories) as a folder tree.
  The **Show types** button filters the tree by type; attachments and agent
  memories are hidden until you turn them on. An object's folder is its
  `cerbo:virtualPath` (the same path `cerbo symlink` nests a note under); a
  folder exists while an object is in it, or until you delete it if you
  created it empty. Click a folder to collapse or expand it (remembered
  per vault). Drag any row, page or folder, to put it anywhere: a line above
  or below a row places it there, a highlighted folder takes it inside, and
  the zone below the list sends it to the root. `Alt+↑`/`Alt+↓` move the
  focused row among its siblings. Right-click a row for **Open**, **Add to
  chat context**, **Move to…**, **Rename**, **Copy link**, **Move up**/**Move down**, **Add
  to view: …** (for every object) and **Delete**; a folder for **New note here**, **New
  database here**, **New canvas here**, **New folder here**, **Rename
  folder**, **Move up**/**Move down** and, when it holds no objects, **Delete
  folder**; empty space for **New note**, **New view**, **New database**,
  **New canvas** and **New folder** (the toolbar's **+** opens the same
  list). The order and the empty folders are stored in
  the vault (the "All notes" view object in `vault/`, synced with git), so
  `cerbo folder list` shows the same tree.
  `j`/`k` move the focus, `Tab` cycles, `Ctrl+P` searches by title.
  **Views**: the dropdown above the tree switches between the default tree
  ("All notes", every object, as described above) and the vault's views, which
  are alternative trees over the vault's objects, for example everything for one
  trip. Make one with **New view**, ask an agent (`view_create`), or use
  `cerbo view create`; a view's `⋯` menu renames and deletes it. A view can
  reference any object (notes, canvases, databases, attachments, ontologies,
  memories): it never moves one, and the same object may stand in several
  places. Drag any stored row, folders included, to put it before or after
  another row, inside a folder or at the end of the root; **Move up**, **Move
  down** (also `Alt`+arrows) and **Remove from view** change that view only, and
  its context menu also offers the object actions (Open, Add to chat context,
  Copy link, Move to…, Rename, Add to view for other views and Delete). A
  deleted object reads "Missing page". A query row lists the pages a SPARQL
  query finds, up to 137, and shows its error if it fails. The view you chose is
  remembered per vault.
- **Editor**: a Write mode and a Preview mode, switched with `Ctrl+E` or the
  floating button; in Preview, `i`, `Ctrl+I` or a double click goes to
  writing, and `Esc` leaves Write mode. Viewers with an edit mode start in view
  mode too: a canvas pans and zooms in view mode, and its cards are edited (add,
  move, resize, connect, delete) only after switching to edit mode. Hovering a
  link shows its address in a small popover; external links including `tg://`
  open in the system's default handler. Saves are queued and written
  atomically; a page changed on disk by another program shows a diff and asks
  before overwriting.
- **Right sidebar**: the tabs **Attachments**, **Links**, **Outline**,
  **Agent** and **History** (`Ctrl+Alt+1` … `Ctrl+Alt+5`). **Links** shows
  the backlinks and outgoing links of the open object and, once semantic
  search is enabled with the panel's **Enable** button, its most similar
  notes with a score (not on Android). Enabling downloads the embedding model
  once (about 490 MB) into the user cache; page text never leaves the
  machine. A new agent chat opens at once and shows a spinner saying the
  agent is initializing while it starts. The **Agent** tab is described in
  [cli.md](cli.md#agents) and in `man cerbo`, AGENT PERMISSIONS.

## Mentions

`[Berlin]{schema:Place}` renders as a highlighted "Berlin" with its type in a
tooltip. An unknown prefix is underlined as unresolved. The syntax is described
in [links-and-annotations.md](links-and-annotations.md).

## SPARQL console

`Ctrl+Shift+E` opens a console for read-only queries over the vault's
knowledge graph. Page IRIs in the results show as titles and open the page.
The last query is kept between runs. The prefixes and result formats are the
same as for `cerbo sparql` ([cli.md](cli.md#query-with-sparql)).

## Git credentials

**Git credentials** in the `⋯` menu lists the remote hosts of your git-backed
vaults and whether a token is stored for each, in the system credential
store. **Forget** removes it (as `cerbo git logout <host>` does), so the next
push or fetch asks again, for example with a new token. A host that no vault
uses any more can be typed in. Tokens never reach the app's window.

## Window

The window has no native frame. Cerbo draws its own toolbar (vault, page
tree, New, back and forward, search, git, history, trash, right panel, `⋯`
and close): drag its empty area to move, double-click to maximize. The
toolbar does not name the open page; the window title (taskbar) is
"page — vault". The only window button is close, which asks for confirmation
like `Ctrl+Q`. On quit, a git-backed vault's uncommitted changes are
committed, and temporary objects you did not save are deleted. The window size is saved when
the window closes (also from the window manager) and restored on start; desktop settings live in
`$XDG_CONFIG_HOME/cerbo/ui.toml`.

## Keyboard shortcuts

Press `F1` in the app for the list, or `Ctrl+Shift+P` for every command. The main ones (`⌘` instead of `Ctrl`
on macOS):

| Keys | Action |
|------|--------|
| `Ctrl+P` | Search objects by title (start with `?` to search the text of pages) |
| `Ctrl+Shift+P` | Show all commands |
| `Ctrl+N` | Create a new note |
| `Ctrl+E` | Switch between Write and Preview |
| `i`, `Ctrl+I` (preview) / `Esc` (write) | Start writing / back to Preview |
| `Ctrl+B` / `Ctrl+I` (write) | Bold / italic |
| `Ctrl+\` / `Ctrl+Shift+\` | Show or hide the page tree / the right panel |
| `Ctrl+Alt+1` … `Ctrl+Alt+5` | Right panel tabs: Attachments, Links, Outline, Agent, History |
| `Ctrl+Shift++` / `Ctrl+Shift+-` / `Ctrl+Shift+0` | Zoom in / out / reset |
| `Ctrl+O` / `Ctrl+Shift+O` | Open vault selector / add a vault |
| `Ctrl+T` | Toggle light/dark theme |
| `Ctrl+Shift+E` | SPARQL console |
| `Ctrl+Q` | Quit (with confirmation) |
| `Alt+←` / `Alt+→` | Back / forward in history (not while typing in a field or the editor) |
| `J` / `K` (preview), `Tab` | Next / previous object, cycle through the sidebar |
| `j` / `k` (preview) | Scroll down / up |
| `r`, `m`, `Del` or `Backspace` (preview) | Rename / move / delete the current note |
| `j` `k` `h` `l` (sidebar) | Next / previous row, collapse or go to parent, expand or step in |
| `Enter`, `m`, `r`, `Del` (sidebar) | Open the object or toggle the folder, move the object or rename the folder, rename, delete (in a view: remove the row) |
| `Alt+↑` / `Alt+↓` (sidebar) | Move the focused row up / down among its siblings (also `Alt+k` / `Alt+j`) |
| `Esc` | Close the active dialog |

## Startup

While the app runs it holds `$XDG_CACHE_HOME/cerbo/desktop.lock`, so no bulk
rewrite of vault files runs under it.

Links in a page: `cerbo:///<uuid>` and `cerbo://<this vault>/<uuid>` open the
page; a link to another vault shows a notice; no other non-web link navigates
the window.

## Links from other applications

On Linux the Nix packages register `cerbo-tauri`, `cerbo-gtk` and
`cerbo-rune` as handlers of `cerbo:` URLs (`x-scheme-handler/cerbo` in their
`.desktop` files), so a click on `cerbo://<vault>/<uuid>` in a browser, a
terminal or an agent's chat opens the object in Cerbo, switching to that vault
first. `cerbo:///<uuid>` opens in the vault Cerbo has open. If Cerbo already
runs, `cerbo-tauri <link>` (or `cerbo-gtk <link>`) hands the link to the
running window over `$XDG_CACHE_HOME/cerbo/desktop-links.sock`, brings it to
the front and exits; otherwise Cerbo starts and opens the link. `cerbo-rune
<link>` opens the link at start. Started without a link a desktop opens a
window of its own, as before.

When another application is the default for `x-scheme-handler/cerbo` in
`mimeapps.list`, make the desktop you want the default there (`xdg-mime
default cerbo-tauri.desktop x-scheme-handler/cerbo`, or on home-manager
`xdg.mimeApps.defaultApplications`). A chooser such as Junction lists all
three.

## Testing

The end-to-end suite in `e2e/` drives the built app through WebDriver; see
[development.md](development.md#end-to-end).
