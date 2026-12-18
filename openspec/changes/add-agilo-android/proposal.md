# Proposal: Agilo on Android

## Why

The agent panel does nothing on a phone: agents are separate programs (an
agent CLI, bubblewrap, `cerbo mcp`) that the daemon starts, and an APK has
none of them. Agilo (change `add-agilo-agent`) needs only HTTPS and an API key,
so it can run inside the app. The person chose: on Android, Agilo is the only
agent.

## What Changes

- On Android the daemon runs Agilo **in the app's process**: the session talks
  ACP to it over in-memory pipes instead of a child's stdio, and Agilo runs on
  its own thread. No bubblewrap: the app's Android sandbox is the boundary,
  and every vault change still goes through the vault's agent level.
- The vault's MCP server (`cerbo mcp`) moves from the CLI into the daemon
  crate, so it can also be served in-process over an in-memory pipe. `cerbo
  mcp` on the desktop is unchanged: it runs the same code over stdio.
- Agilo's MCP host can open the vault's tools in-process: an MCP entry whose
  command is `cerbo:in-process` is served by the moved server, connected to
  the session's socket.
- The agent registry on Android lists only Agilo, always available, signed in
  once `agilo.toml` exists in the app's config directory.
- The agent panel works on the phone as on the desktop: the Agilo set-up form
  when it is not set up, then the chat.

## Capabilities

### New Capabilities

- `agilo-android`: Agilo as the only agent on Android, in-process.

### Modified Capabilities

None.

## Impact

- `cerboid`: in-process ACP transport (`AcpClient::in_process`), Agilo's
  agent loop no longer exits the process, `cerboid::mcp` (moved from
  `cli/src/mcp.rs`, `mcp_guide.rs`, `guide/`), registry and sessions choose
  in-process Agilo on Android (and in tests).
- `cli`: `cerbo mcp` calls `cerboid::mcp::run`; `rmcp` moves with it.
- Android build: no new native dependencies.
