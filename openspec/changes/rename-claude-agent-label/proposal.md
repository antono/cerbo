# Proposal: Call the Claude agent "Claude Agent"

## Why

Cerbo runs Claude through an ACP adapter built on the Claude Agent SDK. The
SDK's branding rules prefer "Claude Agent" for an agent in a menu and do not
permit "Claude Code" as its name there. The agent picker and the daemon's
messages say "Claude Code".

## What Changes

- The agent is named "Claude Agent" in the panel (picker, header, sessions
  list, empty states) and in the daemon's messages and permission requests.
- The tutorial's description of the picker uses the same name.

## Non-goals

- The agent's id stays `claude` (CLI argument, `agents.toml`, RPC, files).
- Text about the Claude Code program itself (its login, files, MCP setup)
  keeps that name.

## Capabilities

### New Capabilities

(none)

### Modified Capabilities

- `desktop-agent-panel`: the name of the Claude agent in the picker.

## Impact

- `src/lib/agent/status.ts`, `cerboid/src/sessions/mod.rs`, the tutorial vault.
