## Context

A message to an agent is `SessionSend { text, context }`; the daemon builds ACP blocks in `build_prompt` from the agent's `promptCapabilities` (`cerboid/src/sessions/mod.rs`). `ContentBlock` already has `Image`, `Audio`, `Resource` (text or blob) and `ResourceLink`, and `AcpClient::prompt` refuses a block the agent did not declare. The composer (`AgentComposer.svelte`) turns paste and drop into plain text. Agilo declares `image: false` and reads only the text of a prompt.

Decided with the user (2026-12-23): files live only with the message, not in the vault; a type the agent or model does not take is sent as a link; the ways in are paste, drag and drop and a paperclip button; Agilo shows a picture to a vision model.

## Goals / Non-Goals

**Goals:**
- Any file can be attached; the agent gets it in the best form it declares, else as a link it can read.
- The same composer on desktop and phone.
- Agilo with a vision model sees pictures.

**Non-Goals:**
- Storing attachments as vault objects.
- `cerbo agent run --attach` (the CLI and its man page stay as they are).
- Showing a picture again in an old message (the feed keeps name, type and size; no call reads the bytes back).
- Recording audio.

## Decisions

### D1. Bytes travel in `SessionSend`
`attachments: Vec<MessageFile>` with `name`, `mime_type` and `data` (base64). The client always sends bytes, also for a dropped path (a Tauri command reads it), so the daemon never opens a path a client names. Limits, checked in the composer and again in the daemon: 10 files, 10 MiB a file, 20 MiB a message. 20 MiB is 27 MiB in base64, under the daemon's 32 MiB line limit.
*Alternative:* an upload call per file before the send. More calls and a half-sent state for nothing at these sizes.

### D2. Files beside the feed
`sessions/<vault-id>/<session>.files/<n>-<name>`, directory 0700 and files 0600 like the feed. `<n>` counts up in the session; `<name>` is the file's name reduced to letters, digits, `.`, `-`, `_`. The `user_message` event gets `attachments: [{ name, mime_type, size, file }]` (no bytes). Deleting a session removes the directory.

### D3. The form the agent gets
For each file, by its kind and the agent's `promptCapabilities`:

| File | Capability | Block |
|---|---|---|
| picture (`image/png`, `jpeg`, `gif`, `webp`) | `image` | `image` with `data`, `mimeType`, `uri` |
| `audio/*` | `audio` | `audio` |
| text (valid UTF-8, no NUL, not a picture or audio type) | `embeddedContext` | `resource` with `text` |
| anything else, or the capability is missing | none | `resource_link` with `name`, `uri`, `mimeType`, `size` |

`uri` is `file://<path of the stored file>`. A binary document (PDF) is always a link, not a `blob` resource: agents read a file by path with their own tools, and adapters are known to drop blob resources without a word.
The blocks come after the text and the context entries. The files directory is created when the session starts and bound read-only at its real path in the bwrap sandbox, so the link works there.
The transcript given to a new agent session on resume names each attachment (`(attached: name)`).

### D4. Agilo
Agilo declares `image: true`. The model list gives `architecture.input_modalities` (OpenRouter); `ModelInfo.images: Option<bool>` holds it.
- The model takes images, or the API does not say: the user message is OpenAI content parts, text and `image_url` with a data URL.
- The model is known not to take images: a text line `Attached picture <name>: <uri>`.
- The API did not say and refuses the request (HTTP 4xx) while the conversation holds pictures: Agilo replaces the pictures with the text lines, asks once more and keeps that for the session's model.
Everything that reads `content` as a string (transcript summary, compaction, token estimate) reads the text parts; a picture counts as a fixed 1000 tokens and is left out of a compaction summary.

### D5. Composer
- Attachments are composer state (`File` objects with a preview URL for pictures), shown as chips above the field with name, size and a remove button.
- Paste: files of the clipboard become attachments; without files the text is pasted as plain text, as before.
- Drop: Tauri delivers OS drops as paths (`onDragDropEvent`), as the editor already uses; a drop over the agent panel is read by a Tauri command (bounded by D1) and attached. A DOM drop with files (tests, other webviews) is taken the same way.
- Paperclip: a button that opens a hidden `<input type="file" multiple>`; this is the phone's way.
- A file over a limit is not attached; a line under the chips says why and goes away with the next change.
- `canSend` counts attachments. `QueuedMessage` carries them; Cancel brings them back.
- The base64 is made when the message goes to the daemon, not when the file is attached.

## Risks / Trade-offs

- A big message blocks one daemon line for its length → the 20 MiB bound.
- An agent that declares `image` but whose model cannot see → the agent's own error is shown in the feed, as any agent error.
- Pictures stay in Agilo's conversation and are sent again every round → compaction drops them; the fixed estimate keeps the window check honest enough.
- Session files outside the vault are not synced to other devices → by decision; the feed still names them.

## Migration Plan

None: old feeds have no `attachments` (read as empty), old clients send none.

## Open Questions

None.
