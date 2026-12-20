## 1. Agents write absolute links

- [x] 1.1 `Call::Permission` answer gains `vault` (the vault id) in `cerboid/src/server.rs`. Verify: daemon test reads it.
- [x] 1.2 The MCP shim keeps the id and passes it to `instructions()`; instructions and `guide::SUMMARY` ask for `[title](cerbo://<id>/<uuid>)`, falling back to `cerbo:///` without an id. Verify: unit test on `instructions()`.
- [x] 1.3 `usage.md` "Link what you mention" and the `cerbo-mcp-usage` skill use the absolute form in replies (the Agilo prompt only speaks of links the person sends, and keeps them). Verify: guide/skill sync test passes.

## 2. Desktop as link handler

- [x] 2.1 `cerbo-desktop.desktop`: `MimeType=x-scheme-handler/cerbo;`, `Exec=cerbo-desktop %u`. Verify: `desktop-file-validate` in the Nix build.
- [x] 2.2 `link_handler.rs`: hand-off client (connect, send, exit) and listener (bind, stale socket, emit `link-open`, focus the window); pending link state and `link_take` command. Verify: unit tests for hand-off and stale socket.
- [x] 2.3 `main.rs` takes an optional link argument and hands it off before starting the app.
- [x] 2.4 Frontend: `openCerboLink(href)` in `stores.svelte.ts`; `+layout.svelte` takes the pending link after the vault opened and listens for `link-open`. Verify: unit test for `openCerboLink` parsing.
- [x] 2.5 e2e `system-link.e2e.ts`: a link handed to the running window opens its page (absolute and vault-local form) and a non-object link shows an error, desktop and phone. A cold start with a link goes through the same `link_take` and is not driven by WebDriver. Verify: e2e passes.

## 3. Docs

- [x] 3.1 `docs/desktop.md` and `docs/links-and-annotations.md` describe the handler and the absolute link form in agent replies.
