## Context

`openNextPage` / `openPrevPage` (`stores.svelte.ts`) take `visiblePageUuids(rows)`, which keeps page rows with a page (`!noPage`), and open them with `openPage`. Objects without a page open through `openCerboObject`, which routes by `openTarget`: a page, a viewer, an attachment opened in another app, a view. While a viewer shows an object, `app.viewer.uuid` is that object and `app.currentUuid` is still the last page.

## Decisions

- **Order from the tree, filter by target.** A pure `steppableUuids(rows, opensInside)` in `page-tree.ts` keeps object rows that are not missing and that `opensInside` accepts: pages always, others when `openTarget` gives `page` or `viewer`. Attachments that would launch another app are skipped, so holding `J` never starts external programs.
- **Start from what is shown:** `app.viewer?.uuid ?? app.currentUuid`.
- **Open with `openCerboObject`**, the same route a click on the row takes.
- Folders are not steps: there is nothing to open. Inside the tree they are already reachable with `j`/`k`.

## Risks / Trade-offs

- [A long run of attachments is skipped silently] → they still are reachable with `j`/`k` inside the tree and Enter.
