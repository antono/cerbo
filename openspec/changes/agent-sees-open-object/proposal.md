## Why

The agent does not know where the person is. "Fix the typo here" or "add this to the list" needs the open page, and since the open page is no longer attached on its own (it costs a whole page of tokens), the agent has to ask. It should know, quietly, which object is open and which sidebar view is shown, and learn when that changes during the chat.

## What Changes

- With each message the window sends what is open: the object in the main area (a page, a database, …) and the sidebar view, each with its UUID and title.
- cerboid gives the agent a short text note naming them as `cerbo:///` links, before the person's text, on the first message of a session (also after a resume) and whenever it differs from the last one sent; otherwise nothing is added.
- The note is not part of the person's message: the feed does not show it and the session history does not record it.
- Works the same for every agent (Claude, Codex, Agilo, …), since external agents' system prompts cannot be changed.

## Capabilities

### New Capabilities

### Modified Capabilities

- `agent-sessions`: a message may carry what is open; the agent gets a note when it changed.

## Impact

- `core/src/rpc/mod.rs`: `SessionSend` gains an optional `open`.
- `cerboid/src/sessions/mod.rs`: the last sent note per live session; `build_prompt` adds the note.
- `src-tauri/src/agent.rs`, `src/lib/agent/store.svelte.ts`, `types.ts`: send what is open at the moment the message goes (a queued message takes it when it is sent).
- Old windows that send no `open` get no note.
