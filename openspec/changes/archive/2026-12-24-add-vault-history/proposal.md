## Why

A git-backed vault shows its history one object at a time, in the History tab. Nothing shows the commits of the vault as a whole. There is no way to see what changed in an uncommitted object or to take an edit back, short of git outside Cerbo. The vault trash has no screen either: deleted objects are listed and restored only from the CLI or by an agent, and nothing empties it.

## What Changes

- A **History** button in the window toolbar, next to the git indicator, for git-backed vaults. It opens the **vault history** in the main area, in place of the editor or viewer:
  - **Uncommitted changes** on top: each changed object (type, title, what changed) with **View diff** (diffable types) and **Discard changes**. Changed vault files that are not objects are listed without buttons.
  - **Commits** below, newest first. An opened commit shows its description and the objects it changed; a diffable object has **Preview**, and its title opens the object.
- **View diff** and **Preview** show the word diff in the main area, as the History tab's Preview does; "Close diff" comes back to the vault history.
- **Discard changes** asks first, then puts the object back as the last commit has it, without a commit: an edited, renamed or moved object gets its committed state back; an object created since the last commit goes to the trash; a trashed or deleted object comes back.
- A **Trash** button in the toolbar, in every vault, with the number of objects in the trash. It opens the **trash** in the main area: the deleted objects, newest first, each with **Restore**, and **Empty trash**, which asks first and then removes them for good.
- Daemon: `git_object_versions` without a commit (the last commit against the object now), new calls `git_discard` and `trash_empty` (a person's client only). Protocol 23.

## Non-goals

- Discarding all changes at once, or changes of vault files that are not objects.
- Reverting a whole commit. Restoring an object from a commit stays in its History tab.
- Branches, a commit graph, search or filters.
- New CLI commands or MCP tools: agents cannot discard or empty the trash.
- Deleting one trash entry for good, pruning the trash automatically, previewing a trashed object.

## Capabilities

### New Capabilities
- `vault-history-view`: the History button and the vault history view — uncommitted objects with View diff and Discard changes, commits with their objects and Preview.
- `trash-view`: the Trash button with its count and the trash view — deleted objects with Restore, and Empty trash.

### Modified Capabilities
- `vault-git`: an object's uncommitted versions and discarding an object's uncommitted changes.
- `object-trash`: emptying the trash.

## Impact

- Core and daemon: `core/src/git/show.rs`, `core/src/trash.rs`, `core/src/rpc/mod.rs` (protocol 24), `cerboid/src/ops.rs`.
- Desktop: Tauri commands; new `VaultHistory.svelte`, `TrashView.svelte`, `TrashIndicator.svelte`; `WindowToolbar.svelte`, `stores.svelte.ts`, `+page.svelte`; the design system catalog.
- e2e: both views on desktop and phone.
- No vault format change; the CLI and the MCP tools do not change.
