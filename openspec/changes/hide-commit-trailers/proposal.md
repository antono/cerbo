## Why

The desktop Commit dialog shows the `Cerbo-*` and `Co-authored-by` trailers in full. They are technical data for tools and agents (which objects changed, by whom); a person committing does not need them, and the long block of uuids pushes the body field and the buttons down, on a phone off the screen.

## What Changes

- The Commit dialog no longer shows the trailers. It shows the subject (what is committed, in words) and the body field.
- The trailers are still built and committed exactly as before; the commit message format does not change.
- The agent still gets the `Cerbo-Object` trailers when it drafts the body.

## Capabilities

### Modified Capabilities
- `vault-git`: "Agent drafts the commit message" says the dialog shows the subject and the body, not the trailers.

## Impact

- Frontend: `src/lib/CommitDialog.svelte` (trailers block and its style removed), comments in `src/lib/git-commit.ts`.
- e2e: `e2e/specs/vault/vault-git-commit.e2e.ts` (desktop and phone runs).
- No backend, CLI, commit message or vault format change. The `vault-git` capability is still in the unarchived change `add-vault-git`; archive that change first.
