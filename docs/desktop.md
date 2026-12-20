# Desktop app

`cerbo-desktop` is a Tauri 2 app with a Svelte 5 frontend and the CodeMirror
Markdown editor. It opens the vaults registered with `cerbo vault add` (or from
its own vault selector) and edits the same vault files the CLI uses. A vault
still in the old `.cerbo/` layout opens a migration dialog first. For a vault in
a folder of its own with no git repository, the dialog also offers "Create
repository and migrate": the old layout is committed first and the migration
after, as `cerbo migrate --git` does.

## Layout

- **Left sidebar**: the pages of the open vault as a folder tree. A page's
  folder is its `cerbo:virtualPath` (the same path `cerbo symlink` nests it
  under); a folder exists while a page is in it, or until you delete it if
  you created it empty. Click a folder to collapse or expand it (remembered
  per vault). Drag any row, page or folder, to put it anywhere: a line above
  or below a row places it there, a highlighted folder takes it inside, and
  the zone below the list sends it to the root. `Alt+↑`/`Alt+↓` move the
  focused row among its siblings. Right-click a row for **Move to…**,
  **Rename**, **Move up**/**Move down** and **Delete** on a page, and **New
  page here**, **New folder here**, **Rename folder** and, when it has no
  pages, **Delete folder** on a folder; right-click empty space for **New
  page** and **New folder**. The order and the empty folders are stored in
  the vault (the "All notes" view object in `vault/`, synced with git), so
  `cerbo folder list` shows the same tree.
  `J`/`K` move, `Tab` cycles, `Ctrl+P` searches by title.
  **Views**: the dropdown above the tree switches between the default tree
  ("All notes", every page, as described above) and the vault's views, which
  are alternative trees over the same pages, for example everything for one
  trip. An agent can make a view on request (`view_create`), or you can with
  `cerbo view create`. A view only references pages: it never moves one, and
  the same page may stand in several places. In a view, **Move up**, **Move
  down** (also `Alt`+arrows) and **Remove from view** change that view only;
  `Delete` removes the row from the view and never deletes the page. A page's
  menu has **Add to view: ...**. A query row lists the pages a SPARQL query
  finds, up to 137, and shows its error if it fails; a page that was deleted
  reads "Missing page". The view you chose is remembered per vault.
- **Editor**: a write tab and a preview tab. Saves are queued and written
  atomically; a page changed on disk by another program shows a diff and asks
  before overwriting.
- **Right sidebar**: the **backlinks** of the open page and, once semantic
  search is enabled with the panel's **Enable** button, its most **similar
  notes** with a score. Enabling downloads the embedding model once (about
  490 MB) into the user cache; page text never leaves the machine.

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

The window has no native frame. Cerbo draws its own title bar (vault · page):
drag it to move, double-click to maximize. The only window button is close,
which asks for confirmation like `Ctrl+Q`. The window size is restored on
start; desktop settings live in `$XDG_CONFIG_HOME/cerbo/ui.toml`.

## Keyboard shortcuts

Press `F1` in the app for the full list. The main ones (`⌘` instead of `Ctrl`
on macOS):

| Keys | Action |
|------|--------|
| `Ctrl+P` | Open page search |
| `Ctrl+N` | Create a new page |
| `Ctrl+O` / `Ctrl+Shift+O` | Open vault selector / add a vault |
| `Ctrl+T` | Toggle light/dark theme |
| `Ctrl+Shift+E` | SPARQL console |
| `Ctrl+Q` | Quit (with confirmation) |
| `Alt+←` / `Alt+→` | Back / forward in history |
| `J` / `K`, `Tab` | Next / previous page, cycle pages in the sidebar |
| `j` / `k` (preview) | Scroll down / up |
| `r`, `m`, `Del` (preview) | Rename / move / delete the current page |
| `j` `k` `h` `l` (sidebar) | Next / previous row, collapse or go to parent, expand or step in |
| `Enter`, `m`, `r` (sidebar) | Open page or toggle folder, move page or rename folder, rename |
| `Alt+↑` / `Alt+↓` (sidebar) | Move the focused row up / down among its siblings (also `Alt+k` / `Alt+j`) |
| `Esc` | Close the active dialog |

## Startup

While the app runs it holds `$XDG_CACHE_HOME/cerbo/desktop.lock`, so no bulk
rewrite of vault files runs under it.

Links in a page: `cerbo:///<uuid>` and `cerbo://<this vault>/<uuid>` open the
page; a link to another vault shows a notice; no other non-web link navigates
the window.

## Links from other applications

On Linux the desktop package registers `cerbo-desktop` as the handler of
`cerbo:` URLs (`x-scheme-handler/cerbo` in its `.desktop` file), so a click on
`cerbo://<vault>/<uuid>` in a browser, a terminal or an agent's chat opens the
object in Cerbo, switching to that vault first. `cerbo:///<uuid>` opens in the
vault Cerbo has open. If Cerbo already runs, `cerbo-desktop <link>` hands the
link to the running window over `$XDG_CACHE_HOME/cerbo/desktop-links.sock`,
brings it to the front and exits; otherwise Cerbo starts and opens the link.
Started without a link it opens a window of its own, as before.

When another application is the default for `x-scheme-handler/cerbo` in
`mimeapps.list`, make Cerbo the default there (`xdg-mime default
cerbo-desktop.desktop x-scheme-handler/cerbo`, or on home-manager
`xdg.mimeApps.defaultApplications`).

## Testing

The end-to-end suite in `e2e/` drives the built app through WebDriver; see
[development.md](development.md#end-to-end).
