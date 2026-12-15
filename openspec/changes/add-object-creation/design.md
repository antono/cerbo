# Design

## Context

- `page::page_list` scans `vault/*/` and keeps only folders that have a `page.md`. The tree (`core/src/tree.rs`), `page::folder_rename` and the README guide all build on it, so non-page objects are invisible to the tree and are not moved when a folder is renamed.
- Every object's `meta.ttl` can already hold `cerbo:virtualPath` (`ObjectMeta::virtual_path`), but only pages are ever given one. On the user's vault (2026-12-15) none of 47 attachments, 4 ontologies and 3 views has one.
- The default view's `view.toml` holds `all_pages = true` (spec `vault-tree-view`, in `tree-layout-as-view`).
- Viewer plugins (`src/lib/viewers/<id>/viewer.ts`, `add-object-viewers`) already open any object; `objectTypeLabel` names its type.
- Creation in the UI: `newPage(path)` (no dialog, "Untitled", title selected), `NewFolderDialog`; views only through MCP `view_create`; `ViewSwitcher` only selects.

See proposal.md for why.

## Goals / Non-Goals

**Goals:**
- One place that knows the creatable kinds; adding a kind (the database in `add-database-crud`) touches only its own folder and its core creator.
- One core listing of objects that the tree, folder rename and layout pruning share.
- No change to any file format in the vault.

**Non-Goals:**
- A plugin API for third parties: kinds are in-tree, like viewers.
- Changing `page_list` callers that mean pages only (README guide, MCP `list_pages`, CLI).
- Putting existing attachments into folders.
- Non-page objects in quick open, search or user views.

## Decisions

### D1. `object_list` beside `page_list`
Core gets `object::object_list(ctx) -> Vec<ObjectEntry { uuid, title, object_type, virtual_path, file }>` that reads every `vault/*/meta.ttl` once (skipping temp names and objects with two classes, as `page_list` does). `page_list` becomes a filter over it (`Product | Source`), so its callers keep their meaning. The tree, `folder_rename` and the layout code (`tree.rs` pruning of pinned folders and order entries) switch to `object_list` minus views.
*Alternative:* widen `page_list` itself — rejected, it would silently put attachments into the README guide and MCP `list_pages`.

### D2. Default view meaning, not format
`all_pages = true` keeps its name and now means "every object except views". Renaming the key would need a migration of every vault for no behaviour gain. The `vault-tree-view` requirement "Default view shows every page" is superseded by `object-tree` "Tree lists every object but views"; when `tree-layout-as-view` is archived its wording is updated to point there.

### D3. Kinds registry in the UI
```
src/lib/object-kinds/
  registry.ts            kinds(), kindById(), kindsInTree()
  page/kind.ts           { id:'page',   label:'Page',   icon, objectType:'Product', inTree:true,  create }
  view/kind.ts           { id:'view',   label:'View',   icon, objectType:'View',    inTree:false, create }
  folder/kind.ts         { id:'folder', label:'Folder', icon,                       inTree:true,  create }
```
Found by `import.meta.glob('./*/kind.ts', { eager: true })`, ordered by an `order` field. `create({ path, viewId })` returns the new uuid (or nothing for a folder, which opens its dialog). The New menu, the Add menu, folder row menus and the palette actions (`object.new.<id>`) are all generated from `kinds()`; `page.new` keeps its id and `Ctrl+N`.
*Alternative:* add `create` to viewer plugins — rejected: pages and folders are not viewers, and attachment viewers cannot create.

```mermaid
flowchart LR
  K[object-kinds registry] --> M1[Toolbar New menu]
  K --> M2[Sidebar Add menu]
  K --> M3[Folder row New]
  K --> P[Palette object.new.*]
  M1 & M2 & M3 & P --> C[kind.create]
  C --> T[Tauri object_create]
  T --> CO[core object_create]
  CO --> PG[page creator]
  CO --> VW[view creator]
  CO -.later.-> DB[database creator]
```

### D4. One `object_create` command, per-type creators in core
Tauri `object_create(objectType, title, virtualPath)` calls `core::object::object_create_typed`, which dispatches to the type's creator: `Product` → `page_create`; `View` → `view_create` with no nodes (virtual path ignored). An unsupported type is an error naming it. MCP keeps its per-type tools (`create_page`, `view_create`); a typed tool is clearer for an agent than a `kind` field.

### D5. Generic move and rename
`page_update_virtual_path` already only touches `meta.ttl`; it becomes `object_move(uuid, path)` for any type (pages keep their command as an alias). `object_rename(uuid, title)` sets the title in `meta.ttl`; for a page it delegates to the existing page rename (which also updates the H1 and slug). An attachment's file keeps its name.

### D6. Type filter in UI settings
The filter is a per-vault list of hidden object types in `ui_settings` (device-local, like collapsed folders), default `["Attachment"]`. A vault with no entry uses the default. The filter is applied in the UI after `object_list`, so folder rename and "can delete folder" still see hidden objects.

### D7. Attachment folder
`attachment_add(ctx, page_uuid, file)` already receives the page; it copies the page's `virtual_path` into the new object's `meta.ttl`. Pasted or dropped files go through the same function.

### D8. Rows
`TreeRow.kind` gains `'object'` with `objectType` and `file`. Icons come from the kind registry for creatable kinds and from a small map otherwise (Ontology, Source, Attachment by viewer). Drag and drop and keyboard moves treat object rows like page rows (they are uuid entries in `order`).

ASCII overview:
```
vault/<uuid>/meta.ttl ──object_list──► [entries] ──minus View──► tree rows
                                            │                       │
                                            │                filter (ui_settings)
                                            ▼                       ▼
                                   folder_rename / prune        sidebar
```

No new dependency or technology is introduced, so there is nothing to validate externally.

## Risks / Trade-offs

- [Many attachments in big folders slow the tree] → They are hidden by default; `object_list` reads only `meta.ttl`, as `page_list` does.
- [A view written by an old build has a `virtualPath`] → Views are filtered by type, never by path.
- [Old builds on another device show no non-page rows] → Nothing in the vault changes format; they just keep their page-only tree.
- [Renaming a folder now also rewrites attachments' `meta.ttl`] → More files in one commit; the change is the intended one and is atomic per object as today.

## Migration Plan

None: no file format changes. Rollback is a revert; objects keep their `virtualPath`, which old builds ignore for non-pages.
