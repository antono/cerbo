# Proposal: Agilo's identity

## Why

The person asked (2026-12-20) that Agilo know what it is and where: the
model it runs on (and when the person switches it), the tokens spent in the
session, the host it works on, how its memory in Cerbo works and how to read
it, who it talks to, with notes when needed; that it always says openly what
goes wrong, what it plans and what it does; that it compacts the
conversation when the window is nearly full; and that it holds the values of
the person, life, knowledge, progress, science, learning and the growth of
the person it talks to, with scientific method and humanism first. The
identity lives in a SOUL.md.

Agilo today knows none of this, and it drops the memory index the cerbo MCP
server sends in its `instructions`.

## What Changes

- A default `SOUL.md` ships with Agilo: who it is, its values, how it works
  (honesty about problems, plans and actions; memory and notes about the
  person; compaction). A `SOUL.md` at the vault root replaces it, so the
  person can change Agilo's character in their vault.
- Each request's system prompt ends with the session's facts: the model (and
  effort), the API host, the context window and the tokens spent, the host
  Agilo works on and today's date.
- The MCP servers' `instructions` (the cerbo server's memory index and
  guides) go into the system prompt.
- A model switch is told to Agilo with the next message.
- Near a full window (80%) Agilo summarizes the earlier conversation, keeps
  the summary in its prompt instead, and tells the person.

## Capabilities

### New Capabilities

- `agilo-identity`: what Agilo knows about itself and how it keeps its window.

### Modified Capabilities

None.

## Non-goals

- A SOUL.md for Claude Code or OpenCode: they have their own prompts.
- An editor for SOUL.md: it is a file in the vault like AGENTS.md.

## Impact

- `cerboid/src/agilo/` (SOUL.md, prompt, agent, mcp), the daemon passes the
  host name (`CERBO_HOST`) to Agilo's sandbox; unit tests with a scripted
  API server.
