## Context

Change `agent-attachments` stores a message's files beside the session feed and gives them to the agent as ACP blocks. Attachment objects of the vault (`page-attachments`) are created only by the desktop app (`attachment_add`, `attachment_upload`, `attachment_fetch`). The daemon knows `AttachmentList` and `AttachmentInfo`; the MCP server offers only `attachment_list`.

A real paste of a PNG works on an X11 display (checked with a real clipboard and Ctrl+V on Xvfb: the paste event carries `image.png`). The person's failure is on GNOME/Wayland and was not reproduced: the app does not start on a headless compositor here. The page editor already has a native fallback for the case "the webview hid the files" (`clipboard_file_paths`).

## Goals / Non-Goals

**Goals:** a pasted picture arrives whether or not the webview exposes it; an agent can add, read, rename, move and delete attachments through MCP; the agent knows where a message's files are.

**Non-Goals:** editing an attachment's bytes; a CLI command; changing the MIME type by hand (it follows the file name); attachments from base64 in a tool call (the person chose path or address).

## Decisions

**D1. Clipboard fallback in Rust.** `agent_clipboard_files` reads the GTK clipboard on the main thread: copied files first (the editor's `linux_clipboard_uris`), else a picture (`wait_for_image`, encoded as PNG, named `pasted-image.png`). The composer calls it when a paste has no file and its text is empty or looks like copied paths. Off Linux it returns nothing, and the text is pasted as before. Alternative, `navigator.clipboard.read()`: not in WebKitGTK.

**D2. Tools follow `mcp-tool-naming`.** `attachment_read` (one object: title, MIME type, size, folder, the file's path), `attachment_create`, `attachment_rename`, `attachment_move`, `attachment_delete`. No `attachment_update`: an attachment has no body to replace, and its metadata is the title and the folder. Restoring stays with `page_restore`, which already restores any object. The page tools keep working on pages only where they did.

**D3. `attachment_create` takes `file` or `url`, never both.** `path` stays the tree folder, as in the other create tools; `title` overrides the name.
- `file` inside the session's attachment directory: read as is (the person sent it to this agent).
- `file` elsewhere: judged by the vault's host access for reading. Refused places are refused. A path the list covers goes on. A path the list does not cover needs the person's approval even when the vault's permission is `auto`: the approval names the file.
- `url`: http(s) only, at most 256 MiB, downloaded after approval, named as the desktop names a dropped address.
- A file is at most 256 MiB, the same limit as a download.

**D4. Writes go through the vault's write gate** like every other object tool: refused under `read`, approved under `approve`, applied under `auto` (except D3's uncovered path). The approval summary says what is added and from where.

**D5. The message text names the files.** After the person's text the prompt gets one line per attachment: name, media type, size and the stored path. An agent that got a picture as an image block still learns the path it can pass to `attachment_create`.

**D6. Download helpers move to `core::http`** (`fetch_bytes`, `fetched_file_name`), used by the desktop and the daemon.

## Risks / Trade-offs

- The Wayland paste failure is fixed by reasoning, not by a reproduction → the e2e run checks the fallback on X11 with a real clipboard; the person checks Wayland.
- `wait_for_image` blocks the main thread while the clipboard owner answers → the same call pattern as `clipboard_file_paths`, which already ships.
- An agent in `auto` could pull any allowed host file into the vault → it can already read those files; the vault trash and git keep the change undoable.
