## Why

The History tab of a page lists the commits that changed it and, opened, shows a line diff squeezed into the side panel. It is hard to read there, and nothing lets the person go back to an older version of the page.

## What Changes

- An opened History entry shows the commit's description and two buttons instead of the diff: **Preview** and **Restore**.
- **Preview** shows, in the main area, the page's text just before the commit against the text the commit left, with the word diff of `agent-change-diff` (removed text struck through in red, added in green). "Close diff" brings the editor back.
- **Restore** brings back the page as that commit left it — its text, title and folder — and commits that as a new commit on top, so no history is lost. When the page has uncommitted edits, a confirmation asks first, since they are replaced.
- Two new daemon calls: `git_page_versions` (read) and `git_restore` (write); protocol 19.

## Capabilities

### New Capabilities
- `desktop-history-panel`: the History tab, its entries, Preview and Restore.

### Modified Capabilities
- `vault-git`: reading a page's versions around a commit and restoring an object from a commit as a new commit.

## Impact

- Core: `core/src/git/show.rs` (versions of an object at a commit and its parent), `core/src/rpc/mod.rs` (`Call::GitPageVersions`, `Call::GitRestore`, protocol 19).
- Daemon: `cerboid/src/server.rs`, `cerboid/src/ops.rs`.
- Desktop: `src-tauri/src/info.rs` (commands), `src/lib/HistoryPanel.svelte`, `src/lib/ObjectDiff.svelte` (a title for the diff), `src/lib/stores.svelte.ts`.
- e2e: the History tab on desktop and phone.
- No vault format change. The CLI and the MCP tools do not change.
