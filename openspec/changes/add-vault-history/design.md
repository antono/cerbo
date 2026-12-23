## Context

A git-backed vault already has, in the daemon: `git_status` (uncommitted objects in vault terms, `head`), `git_log` (commits newest first, optionally of one object), `git_show` (one commit with the objects it changed), `git_object_versions` (an object's text files before and after a commit) and `git_restore` (an object back from a commit, as a new commit). The desktop uses them in the toolbar's git indicator, the Commit dialog and the History tab of the open object (`HistoryPanel.svelte`), whose Preview shows a word diff in the main area through `app.diff` and `ObjectDiff.svelte`.

What is missing is a view of the whole vault's history and two operations on uncommitted work: seeing an object's change against the last commit, and taking it back.

The vault trash (`trash/<timestamp>-<uuid>/`, tracked by git in a git-backed vault) has `trash_list` and `page_restore` in the daemon, used by the CLI and the MCP tools. The desktop has no screen for it, and nothing removes entries (`core/src/trash.rs`: "emptying it stays the user's call").

## Goals / Non-Goals

**Goals:**

- One place that shows the vault's uncommitted objects and its commits, opened from the toolbar.
- Diff and discard for each uncommitted object, with the daemon doing the work so that titles, links and the index stay right.
- A screen for the trash, with its count in the toolbar, Restore and Empty trash.
- Reuse what the History tab already has: the same diff view, the same daemon calls where they fit.

**Non-Goals:**

- Discard all, discard of non-object vault files, reverting a commit, Restore from this view.
- Branches, graph, search, filters.
- CLI commands and MCP tools (no agent may discard or empty the trash).
- Deleting a single trash entry for good; automatic pruning; a preview of a trashed object.
- A phone-only layout: the view is one column that already fits a phone.

## Decisions

### D1. The view lives in the main area, as its own state

`app.mainView` (`'history'`, `'trash'` or null) and `app.historyCommit` (the commit open in the history) in `stores.svelte.ts`; `+page.svelte` shows `VaultHistory.svelte` or `TrashView.svelte` when it is set and `app.diff` is not. One field, so the two exclude each other. Order of precedence in the main area: diff, vault history or trash, viewer, editor.

The toolbar, left to right: git indicator, History (git-backed vaults), Trash (every vault).

```
… [⑂ 3 ↑1] [History] [Trash 2] …
```

```
main area
┌────────────────────────────────────────────┐
│ Vault history                      [Close] │
├────────────────────────────────────────────┤
│ Uncommitted changes                        │
│  note   Plan      edited  [View diff] [Discard changes]
│  image  photo.png created             [Discard changes]
├────────────────────────────────────────────┤
│ Commits                                    │
│ ▸ 22 Dec  Anton  Add the plan              │
│ ▾ 21 Dec  Anton  Import tasks              │
│     a1b2c3d  <description>                 │
│     database Tasks  created  [Preview]     │
│     note     Plan   edited   [Preview]     │
│ [Show more]                                │
└────────────────────────────────────────────┘
```

Every place that clears `app.diff` because an object opens or the vault closes clears `app.mainView` too. The toolbar buttons toggle it (`toggleMainView`) and close open dialogs (`closeAllDialogs`).

*Alternative: a dialog like Commit & sync.* Rejected by the user: too little room for a list of commits with objects.

### D2. "Close diff" returns where the diff was opened

A diff opened from the vault history (`openHistoryDiff`) sets `app.diff` and leaves `app.mainView` at `'history'`, with `app.historyCommit` kept; "Close diff" only clears `app.diff`, so the history shows again with the same commit open. It does not open the object first, as the History tab's Preview does: the object may be trashed or gone. Diffs opened from the History tab or the agent (`openDiff`) clear `app.mainView`.

### D3. Uncommitted objects come from `gitState.status`

The view reads `gitState.status.objects` and `.files`, the state the toolbar indicator already refreshes (on save, on focus, every 15 s, after commit and sync). No second poll. Whether an object gets View diff: its type's `diffable` flag from the type table (`object-types`), and not a pure `trashed` / `deleted` / `moved` change.

### D4. Commits come from `git_log`, objects of a commit from `git_show`

`git_log` without `object`, `limit` 50; "Show more" asks again with `limit + 50` (the call has no offset; at most 1000, its cap). It reloads when `gitState.status.head` changes, like the History tab. Opening a commit calls `git_show` and lists its `objects`: these are computed from the trees, so commits made outside Cerbo (no `Cerbo-*` trailers) show their objects too. Preview is the existing `git_object_versions(object, commit)`.

*Alternative: the objects from the log's trailers.* Rejected: absent for outside commits, and `git_show` on demand is cheap.

### D5. Uncommitted versions: `git_object_versions` without a commit

`Call::GitObjectVersions.commit` becomes `Option<String>`. `None` compares HEAD's tree with the working tree's vault data, which `status.rs` already reads as "the newer side of a comparison" (working tree or a tree); the same file list, order and 256 KiB limit as for a commit.

*Alternative: a new call `git_object_changes`.* Rejected: same answer shape, same client code.

### D6. Discard is a daemon call built from existing writes

`Call::GitDiscard { vault, object }` → `{"result": "reverted" | "trashed" | "restored" | "unchanged"}`. A person's client only (same class as `GitRestore` in the permission match). By the object's place in HEAD and now:

| In HEAD | Now | Discard does | Answer |
|---|---|---|---|
| live | live, changed | `git_restore`'s steps from HEAD, without the commit | `reverted` |
| live | in trash | restore from trash, then as above | `restored` |
| live | gone | recreate the folder from HEAD, then index | `restored` |
| absent | live | move to trash (a person's delete) | `trashed` |
| in trash | live | move to trash, under the name of HEAD's entry | `trashed` |
| absent | in trash | nothing | `unchanged` |
| in trash | in trash | the entry's files from HEAD | `reverted` / `unchanged` |
| in trash | gone | recreate HEAD's trash entry | `restored` |

The body of `git_restore` in `cerboid/src/ops.rs` is split into "bring the object to the state of commit C" (`revert_object`) and "commit it"; discard calls the first with HEAD (`VaultRepo::head_object`), then writes `meta.ttl` as HEAD has it: rename, move and the page write stamp its modification time, and without that the object would stay in `git_status`. Restore needs no such step, since it commits. It works on a detached HEAD (it makes no commit) and refuses a sync waiting on conflicts, as restore does.

```mermaid
flowchart TD
  A[Discard changes] --> B{confirm}
  B -- cancel --> Z[nothing]
  B -- yes --> C[drop the editor's unsaved edits]
  C --> D[git_discard]
  D --> E{HEAD holds it live?}
  E -- yes --> F[rename, move, files from HEAD]
  E -- no --> G[move to trash]
  F --> H[sync index, refresh status, reload open object]
  G --> H
```

*Alternative: `git checkout HEAD -- vault/<uuid>` from the client.* Rejected: it skips the index, the link rewrite of a rename, and LFS pointers.

### D7. The editor's unsaved edits

While the vault history shows, the editor is not mounted, and leaving it already saved its edits. Before `git_discard` the client still runs the editor's leave hooks, so a save that waits lands first and is discarded with the rest, instead of landing afterwards and bringing the edit back. After the discard `refreshAfterObjectChange` reloads the lists and, when the discarded object is the open one, its content (or opens the page behind it when it went to the trash), keeping the view in the main area. View diff runs the same hooks first, so the diff shows what the person sees.

### D8. Confirmation

The design system's `Dialog` with a destructive primary button, as the History tab's Restore confirmation: the object's title, one sentence per case ("Its uncommitted changes will be lost. This cannot be undone." / "It was created after the last commit and will be moved to the trash."), Cancel and a destructive primary button. No "don't ask again".

### D9. The trash count and list come from `trash_list`

`trashState` (`{ vaultId, entries }`) in a small `trash.svelte.ts`, refreshed like the git status: when the vault changes, when `app.pages` changes (delete, restore, discard), on window focus and after a sync. The button shows `entries.length`; the view lists the same entries. `trash_list` gains `kind` (read from the entry's `meta.ttl`, as status does for a trashed object) and `entry`. No count in `git_status`: the trash exists in vaults without git too.

The same object can lie in the trash twice (deleted, recreated, deleted). `page_restore` puts back the newest entry of a uuid, so only that row gets Restore; the older row is shown without it.

### D10. Restore uses the existing call

The desktop reads and writes the open vault through core for a person's own actions (`page_delete` does), so the Tauri commands `trash_list` and `trash_restore` call `core::trash` directly, as the daemon's `trash_list` and `page_restore` do for the CLI and agents. After a restore the client reloads the lists, which refreshes the tree and the count. No confirmation: nothing is lost.

### D11. Empty trash is a new person-only call

`Call::TrashEmpty { vault }` → `{"removed": n}`; `core::trash::empty` removes each entry folder that `uuid_of` recognises and nothing else. Refused to agents in the permission match, like `GitRestore`, whatever the vault's agent level: "even `auto` cannot destroy a page" stays true. Under the vault's index guard, though it touches no live object.

In a git-backed vault the entries were tracked, so the next `git_status` lists them as `deleted`; the person commits that like any change, and the versions stay in history. The confirmation says so. Discard changes on such a `deleted` object brings it back from HEAD (D6, row "gone").

The desktop sends it to the daemon rather than calling core, unlike list and restore: the refusal during conflicts and the person-only rule live there.

### Technologies

Nothing new: gix through `core::git`, Svelte 5, the existing `ObjectDiff` and word diff. No web validation was needed.

## Risks / Trade-offs

- [A new object discarded to the trash still counts as an uncommitted change] → `git_status` lists it as `created, trashed` (the trash is tracked). The view shows that row without Discard changes: there is nothing left to put back, and the trash view restores it or empties it.
- [Empty trash in a vault without git cannot be undone at all] → The confirmation says how many objects and that it cannot be undone; the primary button is the destructive style; no keyboard default on it.
- [A trash with thousands of entries makes `trash_list` slow on every refresh] → It reads one `meta.ttl` per entry; refresh is debounced with the page list. Measure in task 1.5; if slow, a count-only answer can be added.
- [Discard is lossy and one click away from View diff] → Always a confirmation; the button is the secondary one in the row.
- [`limit + 50` re-reads the whole list] → At most 1000 short entries; fine. An offset can be added later without a client change in behaviour.
- [An older daemon ignores the missing `commit` or lacks `git_discard`] → Protocol 23; the desktop restarts a stale daemon (`restart-stale-daemon`).
- [Discard while the agent is writing the same object] → Same as a person's edit racing the agent today: the page write's version check; discard reports the failure and changes nothing.

## Migration Plan

No data migration. Protocol goes to 23; the desktop and the daemon ship together.

## Open Questions

- Should the History tab's "Uncommitted" row get the same View diff and Discard changes? Left out here; easy to add once the calls exist.
