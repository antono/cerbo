## Why

Two things about files in the agent panel do not work for the person (change `agent-attachments` shipped them half done):

- A screenshot on the clipboard does not paste into the composer. The composer takes only what the webview puts into the paste event; the page editor already asks the system clipboard when the webview gives nothing, the composer does not.
- An agent that got a file with a message cannot put it into the vault: the vault's MCP tools only list attachments. There is no tool to add one, rename it, move it or delete it, and a picture given as an image block does not even tell the agent where the file is.

## What Changes

- The composer asks the system clipboard for a picture or copied files when a paste carries no file and no text (or only the path list a file manager leaves beside copied files).
- A message with attachments also tells the agent, in its text, the path of each stored file.
- New MCP tools: `attachment_read`, `attachment_create` (from a file path or an http(s) address), `attachment_rename`, `attachment_move`, `attachment_delete`. With the existing `attachment_list` and `page_restore` an agent manages attachments the way it manages pages.
- The guides (`usage`, `management`), the skills and the vault's `AGENTS.md` text name the new tools.

## Capabilities

### New Capabilities
- `agent-attachment-tools`: the MCP tools an agent reads and changes Attachment objects with.

### Modified Capabilities
- `desktop-agent-panel`: paste falls back to the system clipboard.
- `agent-sessions`: a message with attachments names the stored paths in its text.

## Impact

- `core`: `Call::Attachment{Create,Rename,Move,Trash}`, `http::fetch_bytes`, attachment creation in a folder.
- `cerboid`: MCP tools, daemon handling, approval previews, the prompt text of a message with files, guides.
- `src-tauri`: command `agent_clipboard_files`; the download helpers move to `core`.
- Frontend: the composer's paste handler.
- No CLI change. `devenv.nix` gets `xclip` for the e2e run.
