## 1. Disputed places

- [x] 1.1 `src/lib/conflict-hunks.ts`: parse `merged` into merged runs and disputed places (fallback: the whole page), build the resolved text from the choices, cut context to 3 lines; unit tests in `conflict-hunks.test.ts`. Verify: `bun test src/lib/conflict-hunks.test.ts`.
- [x] 1.2 `src/lib/ConflictDiff.svelte`: the diff of one text conflict with Accept / Reject / Keep both / Undo per place and Use this text.

## 2. Dialog

- [x] 2.1 `SyncConflictsDialog.svelte`: show `ConflictDiff` for text conflicts; remove the Edit textarea and the per-conflict Ask agent; remove `canEdit`, `editStart`, `hasConflictMarkers` from `git-sync.ts` and their tests.
- [x] 2.2 Merge with agent in the footer: comment field, `agentMergePrompt` in `git-sync.ts` (replaces `agentResolvePrompt`), unit tests. Verify: `bun run check`, `bun test src/lib/git-sync.test.ts`.

## 3. Catalog and e2e

- [x] 3.1 Add the conflict diff to the design system catalog; look at it in both themes.
- [x] 3.2 `e2e/specs/vault/vault-git-sync.e2e.ts`: resolve by deciding the place (replaces the edit test), merge with agent with a comment, phone run with `expectOnScreen` / `enlarge()` + `expectReachable()`. Verify: the spec passes on desktop and phone.
