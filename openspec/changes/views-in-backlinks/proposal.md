## Why

A view that lists a page by hand is a link to it, but the page's Backlinks do not show it: the person cannot see which views a page belongs to.

## What Changes

- An object's backlinks also list every live view that names it as a page node (`schema:hasPart` in the view's `meta.ttl`), next to the pages that link to it, ordered together by title.
- Each entry says whether it is a page or a view. The Backlinks panel shows a view with the view icon; a click shows that view in the sidebar instead of opening a page.
- Query nodes do not count (their rows change with the vault and would run every view's queries), and the default "All notes" view never appears.
- `cerbo backlinks` and the MCP backlinks tool list views too, marked as views.

## Capabilities

### Modified Capabilities

- `backlinks`: views that list the object are backlinks.
- `desktop-backlinks-panel`: an entry has a type; a view entry shows the view icon and opens the view.

## Impact

- `core/src/semantic/backlinks.rs`: the query adds views; `BacklinkEntry` gains `objectType`.
- `cli` text/JSON output, `cli/man/cerbo.md`; MCP backlinks tool result.
- `src/lib/LinkListSection.svelte`, `stores.svelte.ts` (`BacklinkEntry`).
