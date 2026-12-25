## Why

Host access gives an agent `host_list`, `host_read` and `host_write`, but the
agent is not told which paths the person shared with it (or whether they are
read-only); it has to guess or ask. A change to the list or its modes also
never reaches a running session.

## What Changes

- cerboid reads the vault's host access setting when a message is sent and
  compares it with what the live session was last told.
- When host access is on and the session has not been told, or whenever the
  on/off state, the path list or a path's mode changes, the agent gets a short
  hidden text note before the person's text: each shared path with its mode
  (`read only` or `read and write`), or that host access is off after it was
  on.
- No note when nothing changed or while host access is off and was never on.
- Works the same for every agent (Claude, Codex, Agilo, …), since it goes
  through the same prompt blocks; the note is not part of the message event or
  the feed.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `agent-sessions`: the agent is told the shared host paths when they change.

## Non-goals

- Changing host tools, their checks or the host access setting UI.
- Interrupting a turn in progress: the note arrives with the next message.
- Per-call approval reminders or a new host tool.

## Impact

- `cerboid/src/sessions/mod.rs`: the last told host setting per live session,
  the note in `send` / `build_prompt`, unit and integration tests.
- `cerboid/tests/sessions.rs`, `cerboid/tests/agilo.rs`: the note reaches the
  fake agent and Agilo and follows changes.
- `cerboid/src/mcp/guide/management.md` and its skill file: say that the agent
  is told the shared paths.
