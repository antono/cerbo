## 1. Paste

- [x] 1.1 `agent_clipboard_files` in `src-tauri` (copied files, else a picture as PNG) with a unit test for the limits
- [x] 1.2 Composer: fall back to it when a paste has no file and no usable text; unit test for the decision
- [x] 1.3 e2e with a real X clipboard: Ctrl+V of a picture, and the fallback; `xclip` in `devenv.nix`

## 2. Daemon and core

- [x] 2.1 `core::http::fetch_bytes` and `fetched_file_name`; the desktop uses them
- [x] 2.2 `Call::AttachmentCreate`, `AttachmentRename`, `AttachmentMove`, `AttachmentTrash`; `AttachmentInfo` answers size and folder
- [x] 2.3 `ops` for the four writes, with previews; host access for a `file` outside the session's files
- [x] 2.4 The message text names the stored files

## 3. MCP

- [x] 3.1 Tools `attachment_read`, `attachment_create`, `attachment_rename`, `attachment_move`, `attachment_delete`
- [x] 3.2 Guides, skills and `AGENTS.md` text name them
- [x] 3.3 Daemon tests: create from a session file, from an address, refusals, rename, move, delete, restore, approval for an uncovered host path

## 4. Checks

- [x] 4.1 `cargo test`, `bun run check`, vitest, the agent e2e specs (desktop and phone), `nix build .#cerbo .#cerbo-desktop`
