# Design

## Context

`cerbo-core` lists Notes through `page_list` and all objects (including Memory)
through `vault_objects_list`. The desktop keeps both lists (`app.pages`,
`app.vaultObjects`) and routes every `cerbo:` link through `openTarget`, which
only returns the `page` target for UUIDs in `app.pages`. A Memory has a
`page.md`, no viewer plugin and is therefore classified as `missing`, so preview
clicks, Write-mode Ctrl-clicks, search hits, canvas links and agent replies all
fail on it. Wikilinks resolve titles against `app.pages` only, and `object-icons`
already maps `Memory` to Brain for sidebar rows while search results and link
lists do not use that map.

## Goals / Non-Goals

**Goals:**
- One notion of "opens in the page editor" shared by links, wikilinks, search,
  backlinks and tree rows: a Note or a Memory.
- One icon map (`object-icons.ts`) for every list that shows object icons.

**Non-Goals:**
- Changing `page_list`, `backlinks_get` or any Rust/CLI/daemon behaviour.
- Adding a Memory creation kind to the New menu.
- Rendering type icons inline in Markdown or inside editor link decorations.

## Decisions

### D1: Memory is a page target in `openTarget`

`OpenSources.objects` already carries `objectType`. When no viewer plugin claims
the object and its type is `Memory`, `openTarget` returns `{ kind: 'page', uuid }`
(the same target as a Note). `openCerboObject` then calls `openPage`, whose
`page_read` reads the object's `page.md` successfully. Alternative: adding
memories to `app.pages` — rejected because `app.pages` is typed `PageMeta[]`
(with a `virtualPath`), is used by text search and command palette actions that
are specified to exclude memories, and would blur the Note/Memory separation in
the core specs.

### D2: Wikilinks match page-like titles

`pageTitles()` adds the titles of Memory objects in `app.vaultObjects` (still
excluding temporary objects), so the preview's `getPages` resolves `[[Title]]`.
A new store helper `pageLikeUuid(title)` looks up a title in `app.pages` first
and then in Memory objects; `PageEditor` uses it for `cerboLinks.pageUuid` and
for `onNavigate`, which calls `openCerboObject(uuid)` instead of `openPage` so
the kind decides how the object opens. Alternative: rewriting `[[Title]]` to a
`cerbo:` link — rejected because it changes the vault's Markdown.

### D3: Reuse `rowIcon` for link and search lists

`GlobalSearch.hitIcon` keeps `kindForObjectType(...).icon` for creation kinds and
falls back to `rowIcon({ uuid, title, objectType })` for types without one
(Memory → Brain, Attachment → its viewer's icon). `LinkListSection` draws
`rowIcon` on entries whose `objectType !== 'Note'` (View keeps its dedicated
button, `data-testid` and sidebar action; Memory gets Brain). Alternative: a new
`object-kinds/memory` plugin without `create` — rejected because `panel-subject`
would then classify an open memory as not a page and drop its Similar notes tab.

## Risks / Trade-offs

- [Title collision between a Note and a Memory] → `pageLikeUuid` prefers the
  Note; `cerbo:///<uuid>` links are unambiguous and remain the form inserted by
  the link picker.
- [Wikilink to a hidden Memory] → the tree filter only hides rows; links and
  search show all objects, consistent with attachments.
- [Icon changes in search for attachments] → the `rowIcon` fallback gives
  attachments their viewer-specific icon, matching the tree rows; existing
  search tests assert type labels and behaviour, not the fallback icon.
