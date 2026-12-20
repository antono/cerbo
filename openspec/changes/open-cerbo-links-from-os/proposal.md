## Why

Agents outside Cerbo (Claude Code, a terminal chat) already name vault objects as `cerbo:` links, but a click on one goes nowhere: no application handles the `cerbo` scheme. And the links they write, `cerbo:///<uuid>`, do not say which vault the object is in, so even a handler would have to guess.

## What Changes

- The Linux desktop package registers `cerbo-desktop` as the handler of `cerbo:` URLs (`x-scheme-handler/cerbo`, `Exec=cerbo-desktop %u`).
- `cerbo-desktop <url>` opens the object the link names. When a Cerbo window is already running, the new process hands the link to it (over a socket in Cerbo's cache directory), the running window comes to the front and opens the object, and the new process exits. Launched without a link, the app starts as before.
- The MCP server instructions and the `usage` guide tell agents the vault's id and ask them to write the objects they name in replies as `[title](cerbo://<vault>/<uuid>)`, which opens from any application. Pages keep `cerbo:///<uuid>` in their text.

## Capabilities

### New Capabilities
- `os-link-handler`: the desktop app as the system's handler of `cerbo:` links.

### Modified Capabilities
- `desktop-agent-panel`: "Vault objects in replies are links" asks for the absolute link form, with the vault id in the instructions.

## Impact

- Desktop: `src-tauri/cerbo-desktop.desktop`, `src-tauri/src/main.rs`, a new `src-tauri/src/link_handler.rs`, `src-tauri/src/lib.rs`; frontend `src/routes/+layout.svelte`, `src/lib/stores.svelte.ts`.
- Daemon/MCP: `cerboid/src/server.rs` (the permission answer names the vault id), `cerboid/src/mcp/mod.rs`, `cerboid/src/mcp/guide.rs`, `cerboid/src/mcp/guide/usage.md`, `.agents/skills/cerbo-mcp-usage/SKILL.md`.
- Docs: `docs/desktop.md`, `docs/links-and-annotations.md`.
- Only Linux registers the scheme; macOS, Windows and Android are out of scope.
