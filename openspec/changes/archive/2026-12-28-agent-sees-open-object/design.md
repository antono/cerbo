## Context

Messages go window → `session_send` (Tauri) → `Call::SessionSend` → cerboid `Sessions::send` → `build_prompt` → ACP prompt blocks. Only Agilo's system prompt is Cerbo's; Claude, Codex and others take theirs from their own CLIs. The person chose a hidden note in the message over a tool or a note with every message.

## Decisions

### D1: The window sends what is open; cerboid decides whether to tell
`SessionSend` gets `open: Option<OpenState>`, `OpenState { object: Option<OpenRef>, view: Option<OpenRef> }`, `OpenRef { uuid, title }`. The window always sends it; cerboid keeps the last state it told the live session and adds the note only when the new one differs. Keeping it in cerboid (not the window) means two windows, a reload or a resume never lose track: a new live session (start or resume) starts with nothing told.

### D2: The note is a text block before the person's text
`Open in Cerbo now: the page [Title](cerbo:///<uuid>); sidebar view [Name](cerbo:///<uuid>). This is where the person is, not part of their message.` The window sends the object type too; the note names it ("the page", "the database", "the view" …) or says that no object is open. `cerbo:///` links are the same form as `@` mentions, which agents already read.

### D3: Not an event
The note is not in `UserMessage`: the feed shows what the person wrote, and a resumed transcript does not need old positions (the first message after a resume gets a fresh note).

### D4: Taken when sent
A queued message takes what is open when it is actually sent, not when it was queued: the agent learns where the person is when it reads the message.

## Risks

- A few dozen tokens per change of page. Switching pages without writing costs nothing.
