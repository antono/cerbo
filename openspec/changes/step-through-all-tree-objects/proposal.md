## Why

`J` and `K` open the next and previous page of the sidebar tree, but they skip every object that is not a note page: canvases, databases, ontologies, image and PDF attachments. The tree shows all of them, so stepping through it with the keyboard stops short of what the person sees.

## What Changes

- `J` / `K` step through every object row of the tree that Cerbo opens itself (pages and objects with a viewer), in tree order, and open it.
- They step from the object that is open, also when it is shown in a viewer.
- Rows Cerbo cannot open itself are skipped: folders (nothing to open), missing objects and attachments that only open in another app.
- Inside the tree, `j`/`k`, the arrows and `Tab` already move over every row, folders included; that stays.

## Capabilities

### Modified Capabilities
- `preview-scroll-hotkeys`: "Sidebar Next Page" and "Sidebar Previous Page" cover all objects of the tree that open in Cerbo.

## Impact

- Frontend: `src/lib/page-tree.ts` (the step order), `src/lib/stores.svelte.ts` (`openNextPage`, `openPrevPage`).
- Tests: vitest for the order, e2e with an object without a page.
