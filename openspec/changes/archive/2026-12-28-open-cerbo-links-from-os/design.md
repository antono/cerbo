## Context

`cerbo-desktop` has no single-instance mechanism: each launch opens its own window. The agent panel already opens `cerbo:` links in replies (`openCerboObjectIn`), switching vault for `cerbo://<vault>/<uuid>`. The MCP shim (`cerbo mcp --vault <name or id>`) knows the vault only by the selector it was given.

## Decisions

### D1 Registration through the `.desktop` file
`MimeType=x-scheme-handler/cerbo;` and `Exec=cerbo-desktop %u` in `src-tauri/cerbo-desktop.desktop`. The desktop environment's `mimeinfo.cache` (built from installed `.desktop` files) then offers Cerbo for `xdg-open cerbo://…`. No runtime registration, no `tauri-plugin-deep-link`: on Linux that plugin only writes the same `.desktop` file.

### D2 Hand-off over a Unix socket, not a single-instance plugin
`tauri-plugin-single-instance` would make every launch reuse the first window, and its D-Bus name is shared by every process of the session, so an e2e app would hand itself to the person's own running Cerbo. Instead the running app listens on `$XDG_CACHE_HOME/cerbo/desktop-links.sock` (Cerbo's cache directory, which e2e already isolates). A launch *with* a link first connects there: on success it writes the link and a newline and exits 0; when nothing listens it removes a stale socket file and starts normally, holding the link until the frontend asks for it. A launch *without* a link never connects, so starting Cerbo twice still gives two windows, as today. Only the app that bound the socket listens; a second window without the socket simply does not receive links.

### D3 Frontend
The backend keeps the link from argv in state; the frontend takes it (`link_take`) after the open vault loaded on start, and listens for `link-open` events for links handed over later. A received link is parsed with `parseCerboUri`: an object link opens with `openCerboObjectIn` (switching vault when another registered one is named, `cerbo:///` meaning the open vault); anything else shows an error. The backend unminimizes and focuses the window when a link arrives.

### D4 Agents write the absolute form
The daemon's `Permission` answer gains the vault's `id`. The shim puts it in the server instructions ("This vault's id is `<id>`"), and the summary and `usage` guide ask for `[title](cerbo://<id>/<uuid>)` in replies. With an older daemon that does not send the id, the instructions keep the `cerbo:///<uuid>` form. Page text (`page_update`, memory bodies) keeps `cerbo:///<uuid>`: the vault rewrites links to itself to that form anyway.

## Risks

- A desktop environment that has another default for `x-scheme-handler/cerbo` in `mimeapps.list` keeps it; the person sets Cerbo as default there (on NixOS with home-manager: `xdg.mimeApps.defaultApplications`).
- Two windows started without links: links go to the one that started first.
