## Why

The Sync conflicts dialog shows a text conflict as two collapsed blocks of raw Markdown ("This machine's text", "The remote's text") and a textarea with git conflict markers. A person cannot see where the two sides differ and has to edit markers by hand. Asking the agent is one button per conflict with a fixed prompt, so the person cannot say how they want the merge done.

## What Changes

- A text conflict is shown as a diff: the page as git merged it, with only the disputed places marked. In each place this machine's text is shown as removed and the remote's as added, with **Accept** (take the remote's), **Reject** (keep mine) and **Keep both**. A choice can be undone. **Use this text** resolves the conflict once every place is decided.
- **BREAKING** (UI only): the textarea for editing the text with conflict markers is removed, with its Edit button.
- **BREAKING** (UI only): the per-conflict **Ask agent** button is removed. One **Merge with agent** button in the dialog footer opens a comment field; sending it asks the vault's agent to resolve every open conflict, the comment added to a built-in merge instruction.
- **Take mine** and **Take theirs** stay for every conflict kind, as does **Abort sync**.

## Capabilities

### Modified Capabilities
- `vault-git`: "Conflicts stop sync" says how a text conflict is reviewed (per disputed place) and how the agent is asked (once for the whole sync, with the person's comment).

## Impact

- Frontend: `src/lib/SyncConflictsDialog.svelte`, new `src/lib/ConflictDiff.svelte` and `src/lib/conflict-hunks.ts`, `src/lib/git-sync.ts` (prompt, removed edit helpers), catalog entry.
- e2e: `e2e/specs/vault/vault-git-sync.e2e.ts` (desktop and phone runs).
- No daemon, CLI, MCP or vault format change: `git_conflicts` already gives `merged`, `local` and `remote`, and `git_resolve` already takes a text. The `vault-git` capability is still in the unarchived change `add-vault-git`; archive that change first.
