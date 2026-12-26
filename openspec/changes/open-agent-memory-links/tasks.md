# Tasks

## 1. Open memory links

- [x] 1.1 In `src/lib/cerbo-open.ts`, classify a Memory object as a `page` target (D1); verify with a `cerbo-open.test.ts` case where the UUID is in `objects` with `objectType: 'Memory'` and not in `pages`, and that an unknown UUID is still `missing`
- [x] 1.2 In `src/lib/stores.svelte.ts`, add `pageLikeUuid(title)` and include Memory titles in `pageTitles()` (D2); verify with unit tests for title lookup and `canOpenObject` on a memory UUID

## 2. Wikilinks to memories

- [x] 2.1 In `src/lib/PageEditor.svelte`, use `pageLikeUuid` for `cerboLinks.pageUuid` and call `openCerboObject` from `onNavigate` (D2); verify with a frontend unit test covering a resolved `[[Memory title]]` in the preview and in Write-mode link decorations, and an e2e check that clicking a link to a memory opens its body in the editor
- [x] 2.2 Verify that a link to a missing UUID stays broken/unresolved and shows the "Nothing in this vault has the id" error; verify with the existing `cerbo-links.test.ts` / `wikilink-plugin.test.ts` tests plus a new case for a memory UUID

## 3. Memory icon in lists

- [x] 3.1 In `src/lib/GlobalSearch.svelte`, fall back to `rowIcon` for types without a creation kind so a Memory hit shows Brain (D3); verify with a `GlobalSearch` unit test or e2e check asserting the Brain icon (or its `data-testid`/aria label) and the "Agent memory" type label, and that Enter opens the memory
- [x] 3.2 In `src/lib/LinkListSection.svelte`, show `rowIcon` for non-Note entries so a Memory backlink/outgoing-link shows Brain while View keeps its dedicated button (D3); verify with a unit test or e2e check on a page with a memory backlink on both desktop and a phone-sized window

## 4. Verification

- [x] 4.1 Run `bunx vitest run`, `bun run check` in the dev shell and `openspec validate open-agent-memory-links --strict`; verify no failures
- [x] 4.2 Build the desktop app with `nix build .#cerbo-desktop` and run the new e2e spec on desktop and phone sizes; verify all pass
