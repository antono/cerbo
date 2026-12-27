## Context

`git_conflicts` answers, for a text conflict, the page's `base`, `local`, `remote` and `merged` texts. `merged` is the working-tree `page.md`: what git merged by itself, with `<<<<<<< local` / `=======` / `>>>>>>> remote` blocks where both sides changed the same lines (`core/src/git/sync.rs`, labels `base`, `local`, `remote`). `git_resolve` takes `ours`, `theirs` or a whole text. The dialog (`src/lib/SyncConflictsDialog.svelte`) is the only client.

## Goals / Non-Goals

**Goals:** a person sees where the sides differ and decides each place with one click; one way to hand the whole merge to the agent with a comment.

**Non-Goals:** no daemon or protocol change; no free text editing in the dialog; no review of what git merged by itself; no diff for title, property and deleted conflicts (they keep Take mine / Take theirs).

## Decisions

- **D1. Disputed places come from `merged`, not from a second three-way merge in the window.** The window parses the marker blocks of `merged` into runs of merged text and conflicts (`conflict-hunks.ts`). Git already made the merge; a diff3 in TypeScript could cut the places differently from what is on disk and what the agent sees. A `|||||||` base part (diff3 style) is skipped. When `merged` is missing or holds no block, the whole page is one disputed place (`local` against `remote`).
  - A page whose own text holds a line that starts with `<<<<<<<` would be cut wrongly. The parser needs the full `<<<<<<<` … `=======` … `>>>>>>>` sequence; anything else stays plain text. Accepted: the old textarea had the same limit.
- **D2. Three choices per place: remote, local, both** (local's lines, then the remote's). The resolved text is the merged runs with each place replaced by its choice, sent as `git_resolve` content, so the commit trailer stays `text edited by user`.
- **D3. Inside a place the two texts are shown as a word diff** (`word-diff.ts`, as `ObjectDiff` does): this machine's words struck through, the remote's marked as added. Merged text around a place is cut to 3 lines of context with a "N unchanged lines" mark, so a long page stays short.
- **D4. The diff is always open for a text conflict.** No Edit button to find first. The list is still read again every few seconds; a conflict keeps its row while it stays open, so its decided places survive the refresh.
- **D5. Merge with agent is one prompt for the sync.** It names every open conflict (object and title JSON-quoted as data, as today), tells the agent to read them with `git_sync` and resolve each with `git_resolve`, keeping both sides' changes where it can; the person's comment follows as their instruction. Objects that are uuids go along as context. The per-conflict prompt is removed.

## Risks / Trade-offs

- No manual editing in the dialog → a merge that needs new wording goes through the agent, or Take mine and an edit afterwards.
- The agent may resolve only some conflicts → the rest stay in the list; the button can be used again.
