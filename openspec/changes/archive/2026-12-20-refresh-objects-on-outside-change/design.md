## Context

`canOpenObject(uuid)` decides whether a `cerbo:` link is drawn resolved, from `app.pages`, `app.vaultObjects` and `app.views`. These are loaded when a vault opens and reloaded by the app's own actions (`loadPages()` and friends), by git sync and by the built-in agent's `page_changed` events. The desktop app reads the vault directly through `cerbo_core` (not through `cerboid`), and it already watches the objects folder (`start_watcher` in `src-tauri/src/index.rs`) to keep its semantic index current and to report `page-file-changed` for the open page. Nothing tells the lists that an object came or went.

## Goals / Non-Goals

**Goals:** pages and other objects created, deleted, renamed or moved outside the app show up in links, tree, search and views within about a second, without reopening the vault.

**Non-Goals:** what happens to the open page when it is deleted outside the app (unchanged); watching anything outside the objects folder (`cerbo.toml`, `trash/`); changes in a vault that is not open.

## Decisions

### D1: Report "objects changed", not each object

A second worker beside the index worker gets the uuid of every object the watcher reports, debounces them (200 ms quiet, like `page-file-changed`) and emits one `vault-objects-changed` event `{ vaultId }` per burst that changed something. An import of 137 pages makes one reload, not 137. The frontend reloads everything, so a list of uuids would add nothing.

### D2: Compare what the lists show, not which files changed

Every save rewrites `meta.ttl` to stamp `dateModified` (`write_page_content`), so "`meta.ttl` changed" cannot tell a rename from typing. The worker instead keeps, per object, what the lists show: whether its folder exists, whether it has a `page.md`, and its type, title, virtual path, slug and MIME type from `meta.ttl`. It reads them for the whole vault when it starts, re-reads them for each object of a burst, and emits only when one differs. A save changes only text and `dateModified`: no event. Lost watcher events (rescan, error) re-read the whole vault and emit. The app's own create, rename or move also emits, and reloads once more than needed, which is harmless.

Alternatives considered: let the frontend reload whenever `page-file-changed` names an unknown uuid. That misses objects without a `page.md` (attachments, ontologies, databases), deletes and renames. Reacting to any change of an object folder or `meta.ttl` fires on every save.

### D3: The frontend reloads what the vault's objects feed

A listener started once in `+layout.svelte` reloads, for the open vault only, `loadPages()` (pages, tree objects, layout, views of the tree), `loadVaultObjects()`, `loadViews()` and `loadPrefixMap()` (an import also adds an ontology). Events for another vault id are ignored. The editor already redraws its link styling when these lists change.

## Risks / Trade-offs

- A large vault reloads its lists after each outside burst; `page_list` reads every `meta.ttl`. Bursts are debounced, and outside changes are rare next to typing, which does not trigger it.
- Each save costs the worker one read of that page's `meta.ttl`, and the vault open one read of every `meta.ttl` on a background thread.
