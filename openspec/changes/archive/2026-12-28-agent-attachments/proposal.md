## Why

The agent window takes text only: a pasted screenshot or a dropped PDF is lost, so the person cannot show the agent a picture or hand it a file that is not in the vault. ACP carries images, audio and embedded files in a prompt, and the agents and vision models behind them can use them.

## What Changes

- The composer takes files three ways: paste, drag and drop, and a paperclip button that opens the file chooser (the way that works on a phone). Each file is a removable chip above the field, a picture with its thumbnail.
- A message may be its attachments alone. Attachments wait in the queue with their message and come back into the composer on Cancel.
- The daemon keeps the files of a message beside the session's feed, outside the vault, and removes them with the session. The feed records their names, types and sizes; a sent message shows them as chips.
- The agent gets each file in the richest form it takes (its ACP `promptCapabilities`): a picture as an image block, audio as an audio block, a text file as an embedded resource. A file the agent does not take that way goes as a `resource_link` to its `file://` path, which the sandbox lets the agent read.
- Agilo takes pictures: it sends them to a model that reads images and gives any other model the link to the file.
- **BREAKING** for nobody: `SessionSend` gains an optional `attachments` list; older clients send none.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-agent-panel`: the composer takes files (paste, drop, paperclip) and shows them as chips; pasted text stays plain text; a sent message shows its attachments.
- `agent-sessions`: a message carries attachments; how they are stored, bounded, given to the agent and removed.
- `agilo-agent`: Agilo accepts pictures and gives them to the model as images or as links.

## Impact

- `core/src/rpc`: `Call::SessionSend.attachments`, `SessionEventBody::UserMessage.attachments`.
- `cerboid`: `sessions` (storage, prompt blocks, delete), `sandbox` (read-only bind of the session's files), `agilo` (image input, model modalities), `fake-acp-agent` (reports the blocks it got).
- `src-tauri`: `session_send` passes attachments; a command reads dropped paths.
- `src/lib/agent`: composer, queue, store, feed, types.
- e2e: desktop and phone specs for the three ways in and for an agent with and without image support.
- Not in this change: `cerbo agent run --attach`, saving a pasted file into the vault, picture previews in old messages.
