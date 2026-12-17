# Proposal

## Why

`auto` is meant to let the agent work without the person. Today it still stops
for an approval card on every shell command, on every call of the user's own
MCP servers, on any tool Cerbo does not recognise, and on `ontology_import`.
In practice the agent waits on almost every step, so `auto` is hardly
different from `approve`. The user decided (2026-12-17) that under `auto` no
tool call asks.

## What Changes

- **BREAKING (behaviour):** under `auto` every tool permission request of the
  agent is allowed without a card: shell commands (in the sandbox and with
  `agent.sandbox = "none"`), the user's own MCP servers, the web, and tools
  Cerbo does not recognise.
- **BREAKING (behaviour):** `ontology_import` no longer asks under `auto`; it
  still asks under `approve`.
- `read` and `approve` are unchanged: every agent tool asks.
- Unchanged too: text-only sessions refuse every tool, the never-reachable
  paths stay unreachable, host access keeps its own path list (an unlisted
  path still asks), and the agent's built-in file tools stay denied.
- The `auto` hint and the switch warning say that the agent also runs
  commands and uses the user's tools without asking.

## Capabilities

### Modified Capabilities

- `agent-sessions`: "The agent can search the web and run commands" — `auto`
  allows every command and tool.
- `cerbo-mcp`: "Ontology import always asks" — asks only under `approve`.

## Impact

- `cerboid/src/sessions/permission.rs` (`decide`), `cerboid/src/server.rs`
  and `core/src/rpc/mod.rs` (`always_asks`), comments in
  `cerboid/src/sandbox.rs`.
- `src/lib/agent/permission.ts` texts.
- Security: an agent in an `auto` vault can use the user's ssh keys (through
  the ssh-agent) and MCP accounts without a person seeing it first. That is
  what `auto` now means; the switch to `auto` already asks for confirmation
  and its warning says so.
