## Context

Agent writes go through the daemon (`cerboid/src/server.rs`, the write job), which already emits `SessionEventBody::PageChanged { path }` into the feed of the session whose agent made the write. The feed groups those into one "Changed:" row per object and turn (`src/lib/agent/feed.ts`). Nothing keeps the old text.

## Goals / Non-Goals

**Goals:** show what one turn of the agent did to a page or memory, as a word diff, in the main area.

**Non-Goals:** diffs of views, databases or ontologies; rendered-Markdown diffs; reverting a change from the diff; diffs of the person's own edits.

## Decisions

### D1. The texts travel in the event
`PageChanged` gains optional `before` and `after`. The write job reads `vault/<uuid>/page.md` just before it runs the write (the id from `target_page` or, for a memory, its uuid; empty for a create) and again after it, for objects of type Product or Memory. No new store: the feed already persists, replays and is capped. Alternatives: diffing against git HEAD mixes in the person's edits and is empty after a commit; a side store of snapshots needs its own cleanup.

### D2. The row keeps the first `before` and the last `after`
`feed.ts` already folds a turn's events for one object into one row; the row now keeps the `before` of its first event and updates `after` from each later one. The diff is then exactly the turn's change, whatever happened in between.

### D3. 256 KiB per text
Above it both texts are left out and the row opens the object as before, so a huge page cannot eat the 64 MiB feed.

### D4. Word diff in the frontend with jsdiff
`diffWordsWithSpace` from the `diff` package (already in `node_modules` as a transitive dependency; made direct). The diff is computed once when the view opens, in `src/lib/word-diff.ts`, so it can be unit-tested.

### D5. The diff takes the editor's place
`app.diff = { uuid, before, after } | null`. `openPage` / opening any object clears it; `openDiff` opens the page (so title, tree and right panel follow) and then sets it. `+page.svelte` shows `ObjectDiff` instead of `PageEditor` while it is set. The text shows raw (Markdown source), wrapped, with `<del>` (red, struck) and `<ins>` (green) runs.

## Risks / Trade-offs

- Feeds grow with page texts → bounded by D3 and the existing 64 MiB cap.
- A page edited outside the agent between two of its writes in one turn: the diff includes that edit. Accepted; it is rare and still true to the text.
