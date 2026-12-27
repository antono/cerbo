# Design

## Context

Views store their tree in `view.toml` (`core/src/view.rs`) and the desktop
edits it through `view_nodes`/`view_update`. The current node kind `page`
only validates and resolves objects with `page.md`; the sidebar disables
dragging in views (`PageList.svelte`), and object row menus hide "Add to
view" for objects without a page. Links are handled in several places
(`link-guard.ts`, `wikilink-plugin.ts`, `agent/markdown.ts`, `navigation.rs`)
with slightly different scheme allow-lists, and the Tauri opener scope only
covers default web/mail schemes.

## Goals / Non-Goals

**Goals:**
- One uniform view node for any object, backward compatible with `page`.
- Arbitrary drag placement in a view that edits only stored nodes.
- One shared definition of external link schemes for UI and Rust guard.
- A global link address popover with no dependency on a specific renderer.

**Non-Goals:**
- Renaming view folders, editing generated query children, or nested views
  being excluded (any vault object may be referenced).

## Decisions

- **View node kind**: rename `ViewNode::Page` to `Object` with serde rename
  `object` and alias `page`. Existing files and callers using `kind: "page"`
  still parse; new writes use `object`. Resolution returns `Page` when the
  object has `page.md` and `Object` otherwise, so the sidebar's existing row
  rendering and viewer opening are reused.
- **Validation**: an object node only requires the UUID to name a live vault
  object (`meta.ttl` or `page.md`); missing objects resolve as missing rows.
  Membership `schema:hasPart` triples cover every referenced object.
- **View drag model**: pure helpers in `view-tree.ts` operate on stored paths
  (`number[]`) and drop zones (`before`, `after`, `inside-first`,
  `inside-last`, plus root-end). Removal runs first, paths are adjusted for
  shifted siblings, then insertion happens; folder cycles and no-op drops
  return null. `PageList.svelte` reuses the existing mouse drag machinery and
  routes view drops to these helpers. Query nodes act as leaf targets because
  their children are computed, not stored.
- **Context menus**: `tree-menu.ts` stops suppressing "Add to view" for
  page-less objects and gains Copy link. The same `objectRowMenu` is used for
  object rows in a view, with view-specific order/remove entries passed in.
- **External links**: `link-guard.ts` exports the external scheme regex
  (`http`, `https`, `mailto`, `tel`, `tg`) used by preview click handling and
  agent markdown; DOMPurify allows `tg:`; `navigation.rs` opens the same
  schemes; `capabilities/default.json` adds a scoped
  `opener:allow-open-url` permission for `tg:*`.
- **Link popover**: a small DOM-only module (`link-preview.ts`) installs a
  single `role="tooltip"` element on `<body>` and delegates `mouseover`,
  `mouseout`, `focusin`, `focusout`, scroll, pointerdown and Escape. It reads
  the link's `href` (skipping empty and `#`) and positions itself below or
  above the link within the viewport.

## Risks / Trade-offs

- **Existing view files with `kind = "page"`** → serde alias keeps them
  readable; tests cover both kind spellings.
- **Dropping a folder into its own subtree** → pure helper rejects prefixed
  paths before writing and the UI shows no drop indicator.
- **Opener scope** → only adds `tg:*` alongside the default URL scope rather
  than allowing arbitrary schemes.
- **Popover over drawer/menus** → uses a high fixed z-index and
  `pointer-events: none`.
