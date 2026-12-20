## Context

`HistoryPanel.svelte` lists `git_log` entries for the open object and, when one is opened, fetches `git_show` and draws the page's unified diff. `agent-change-diff` added a word-diff view (`ObjectDiff.svelte`, `app.diff`, `openDiff`) that takes the editor's place. `core::git` has `commit_objects` (commit only some objects).

## Decisions

### D1. Two new daemon calls
`GitPageVersions { vault, object, commit }` → `{ before, after }` reads blobs `vault/<uuid>/page.md` from the commit tree and its first parent. `GitRestore { vault, object, commit }` is a write. `git_show` is left as is: it serves the MCP tool too, and full texts there would bloat what agents read. Protocol 19: an older daemon would answer the calls with a parse error.

### D2. Restore goes through the ordinary writes
The commit's `meta.ttl` is parsed with `ObjectMeta::from_turtle`; the daemon then runs `page_rename` when the title differs, `page_move` when the folder differs and `page_edit` with the commit's text, in the vault's write queue, so annotations, the index and the tree follow as for any edit. Then `commit_objects([uuid])` with `Trigger::User` and a body "Restored from <short id>." (`commit_objects` gains an optional body). Writing `meta.ttl` by hand would skip the index.

### D3. The frontend asks, not the daemon
The panel first runs the editor's leave hooks (`runEditorLeaveHooks`), refreshes the git status, and asks only when the page then has uncommitted changes. After Restore it reopens the page and refreshes the status, which reloads History.

### D4. One diff view for both
`app.diff` gains a `title`; the agent's row passes "Changes by the agent", Preview passes "Changes in <short id> · <subject>".

## Risks / Trade-offs

- An object the commit made and later trashed: Restore is offered only from the open page's History, where the object exists; a commit without the object is refused.
- Database or view objects in History: Preview shows their `page.md` (often empty). Restore still restores title and folder. Accepted for now.
