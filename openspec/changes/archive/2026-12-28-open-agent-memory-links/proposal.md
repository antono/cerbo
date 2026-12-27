# Proposal

## Why

Agent memories are stored as vault objects with a Markdown body, and the editor's
link picker offers them alongside pages. A link to a memory (`cerbo:///<uuid>` or
`[[Title]]`) is shown as broken and clicking it reports "Nothing in this vault has
the id …", because the desktop opens only the objects returned by `page_list`
while memories are excluded from that list. Memories in search results and link
lists also lack the icon that identifies them in the sidebar tree.

## What Changes

- Resolve links to Memory objects in the desktop: `cerbo:///<uuid>` links render
  and open as resolved, and click/Ctrl-click opens the memory in the page editor
  like a page.
- Resolve `[[Title]]` wikilinks whose title names a Memory and navigate to it.
- Show the Memory icon (the same Brain icon as its tree row) on memory entries in
  search results and in the backlinks / outgoing links lists.

## Capabilities

### New Capabilities
None.

### Modified Capabilities
- `cerbo-link-resolution`: links to a Memory open it in the page editor, and
  wikilinks by a memory's title resolve.
- `agent-memory`: a Memory is marked with its own icon wherever objects are
  listed as links or results, and links to it open in the editor.
- `object-search`: a Memory search hit shows its type and its own icon.
- `desktop-backlinks-panel`: a backlink entry of type Memory shows its own icon.

## Non-goals

- Adding agent memories to the "New" menu or letting the person create them in
  the UI (memories stay agent-written).
- Including memories in text or semantic search results or in MCP page tools.
- Changing how `cerbo-core` stores, links or indexes memories.

## Impact

Desktop frontend only: `src/lib/cerbo-open.ts`, `src/lib/stores.svelte.ts`,
`src/lib/PageEditor.svelte`, `src/lib/GlobalSearch.svelte`,
`src/lib/LinkListSection.svelte` and their unit and e2e tests.
