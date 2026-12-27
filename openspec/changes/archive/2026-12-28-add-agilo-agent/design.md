# Design: Agilo, the built-in agent

## Context

`cerboid` runs agents as ACP processes (design D11 of `add-cerboid-daemon`):
the registry finds the binary, `sandbox::plan` builds the bwrap launch, the
ACP client drives `initialize`, `session/new` (with the `cerbo` MCP server)
and `session/prompt`. The scripted `fake-acp-agent` already shows the agent
side: a blocking stdin reader, JSON-RPC lines out, MCP servers started from
`mcpServers` and driven over stdio.

## Goals / Non-Goals

**Goals:** a minimal agent that needs only an API key; reuse the whole session
machinery; no new crates.

**Non-Goals:** file or shell tools, `session/load` (Agilo sessions are not
resumable), modes, images, provider-specific APIs (Responses API, Anthropic
Messages), token accounting. Android is a separate change: there Agilo is
the only agent and runs inside the app (an APK has no agent binaries, no
bubblewrap and no `cerbo mcp` process).

## Decisions

### D1. A separate ACP binary, not an in-daemon agent

Agilo is `cerboid/src/bin/agilo.rs` (binary `cerbo-agilo`) with its logic in the
library (`cerboid::agilo`) so it is unit-tested. As an ACP process it gets the
sandbox, the per-session `cerbo mcp` with its approvals, crash isolation and
the panel for free. An in-daemon agent would need a second session path.

### D2. Blocking I/O on threads

Like the fake agent: one thread reads stdin into a channel; the turn loop runs
on the main thread. The HTTP request and each MCP call run on a worker thread
whose result comes back over a channel, so the main loop can still see
`session/cancel` and abandon the worker. HTTP is `ureq` 3 with rustls (its
bundled web roots, so no CA files are needed in the sandbox).

### D3. Streaming Chat Completions

`stream: true`, Server-Sent Events read line by line. Text deltas go to the
client as `agent_message_chunk` at once; `tool_calls` deltas are merged by
`index` (id, name, argument fragments). A server that ignores `stream` and
answers with one JSON body is accepted too.

### D4. Tools = MCP tools, named `<server>__<tool>`

At the first prompt of a session Agilo starts every stdio entry of
`mcpServers` (MCP `initialize`, `notifications/initialized`, `tools/list`) and
offers each tool as a function `<server>__<tool>` with its `inputSchema` as
`parameters`. Names are cut to OpenAI's 64-character limit and characters
outside `[A-Za-z0-9_-]` become `_`; a map keeps the original pair. A failed
server is left out with a warning in the first answer. An MCP call waits up
to the daemon's approval timeout plus a margin (15 minutes), since a write
in `approve` mode waits for the person.

### D5. Settings file as the login file

`<config_dir>/agilo.toml` (TOML, see the project preference) is written by
`cerbo_core::agilo::save` with mode 0600 through `fsio`. The registry treats it
as Agilo's login file: `logged_in` follows its existence, the sandbox binds it
read-only to `~/.config/cerbo-agilo/agilo.toml` in the agent home (a symlink in
`sandbox = "none"` mode), and its directory is already protected (it is the
config directory). `cerbo-agilo` reads `$AGILO_CONFIG`, else that home path.
The key never reaches the web view: the Tauri command `agilo_settings_get`
returns `base_url`, `model` and `has_key`; `agilo_settings_set` takes an
optional key and keeps the stored one when it is empty.

### D6. Conversation in memory

Each session keeps its messages in memory for the life of the process; the
daemon's session store keeps the transcript the panel shows. `loadSession` is
false, so an Agilo session is not resumable after the daemon restarts.

### D7. Prompt content

Text blocks are passed as they are; `resource_link` becomes
`<name>: <uri>`; an embedded `resource` becomes its URI followed by its text.
That is how the chat context feature's attached objects reach Agilo.

## Risks / Trade-offs

- [Providers differ in streaming tool-call deltas] → merge by `index`, fall
  back to `id`; tested with recorded shapes of OpenAI and Ollama.
- [A long tool loop costs money] → 25 rounds per prompt, then the turn ends
  with a message saying so.
- [The key in a plain file] → mode 0600 in the user's config directory,
  the same as the other agents' own login files.

## Testing

- Unit: SSE parsing and tool-call merging, tool name mapping, prompt block
  conversion, settings round trip (mode 0600, key kept).
- Daemon integration: a session with `cerbo-agilo` against an in-process mock
  OpenAI server on 127.0.0.1 answering with text and with a tool call to
  `cerbo__list_pages`.
- e2e (desktop and phone): the set-up form, saving, and a chat answered by a
  mock server started by the e2e session.
