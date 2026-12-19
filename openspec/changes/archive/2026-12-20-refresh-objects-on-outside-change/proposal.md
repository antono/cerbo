## Why

The desktop app keeps the vault's pages, objects, views and prefixes in memory and reloads them only after its own actions, a git sync or a page change of the built-in agent. A page made outside the app — `cerbo import-vault`, `cerbo page create`, an outside agent through the cerbo MCP server — stays unknown to it: a `cerbo:///<uuid>` link to that page is drawn broken, the page is missing from the tree and search, while the CLI, `backlinks` and `cerbo index` all find it. A page deleted, renamed or moved outside the app stays listed under its old title or place in the same way.

## What Changes

- The vault's file watcher in the desktop app reports, debounced, that the vault's objects changed whenever an object folder appears or goes away (create, import, trash, restore, git) or an object's `meta.ttl` changes (title, place, type), and when the watcher lost events.
- On that report the app reloads the page list, the object list, the views and the prefix map of the open vault, as it does after its own changes. Links, the tree and search then show the new state without reopening the vault.
- The editor's own saves write only `page.md` and `annotations.ttl`, so typing in a page causes no reload.

## Capabilities

### New Capabilities
- `vault-outside-changes`: the open vault's lists follow objects created, removed or re-described outside the app.

## Impact

- Backend: `src-tauri/src/index.rs` (watcher, new `vault-objects-changed` event).
- Frontend: `src/lib/stores.svelte.ts` (listener, reload), `src/routes/+layout.svelte` (starts the listener).
- e2e: new `e2e/specs/vault/outside-objects.e2e.ts` (desktop and phone runs).
- No vault format, CLI or daemon change.
