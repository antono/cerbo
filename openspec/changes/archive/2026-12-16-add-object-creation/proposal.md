# Proposal

## Why

The vault is getting more object types, databases first, but the desktop app only knows how to make and show pages. Each type has its own path or none: pages through `page.new`, folders through a dialog, views only through MCP, databases nowhere. The sidebar tree lists only objects with a `page.md`, so a new database would have nowhere to live. Adding a type should mean adding one descriptor, not another button, menu entry and list.

## What Changes

- **Object kinds registry.** A kind is a folder `src/lib/object-kinds/<id>/` whose `kind.ts` declares `id`, `label`, `icon`, the `ObjectType` it makes (none for folders), whether it shows in the tree, and how it is created. Kinds are found at build time, like viewer plugins. First kinds: page, view, folder.
- **One "New" menu.** The toolbar's new button, the empty-sidebar Add menu and a folder's row menu offer "New ▸ <kind>" from the registry. The command palette gets `object.new.<kind>` for every kind. `Ctrl+N` still makes a page.
- **Created without a dialog.** Every kind but folder is made at once as "Untitled <kind>" and opened with its title ready to edit, as a page is today. A folder still asks for its name.
- **Tree shows every object.** The "All notes" tree lists objects of every type except views, placed by `virtualPath`, each with its type's icon. A row opens its object through the viewer registry; its menu offers Open, Move, Rename and Delete.
- **Type filter.** The tree has a filter of object types, kept per vault on this device. Attachments are hidden by default.
- **Attachments land next to their page.** An attachment added to a page gets the page's `virtualPath`.
- **Views get a UI.** A new view is empty and becomes the active one. The view switcher offers Rename view and Delete view.
- **Generic backend.** Core lists all objects (`object_list`) and creates one of a given type (`object_create`); moving and renaming work for any object. The `view.toml` format of the default view is unchanged.

## Capabilities

### New Capabilities
- `object-creation`: the object kinds registry, the New menu, and creating an object of any kind without a dialog.
- `object-tree`: listing objects of every type in the sidebar tree, their rows and actions, and the type filter.

### Modified Capabilities
- `page-attachments`: a new attachment takes the folder of the page it was added to.

## Non-goals

- Database creation and editing: `add-database-crud` adds the database kind to this registry.
- Views as rows in the tree: views stay in the view switcher only.
- Moving existing attachments into folders: they stay at the root, hidden by the default filter.
- Quick open and search over non-page objects.
- Objects other than pages inside user views (`nodes`).
- CLI commands for creating non-page objects.

## Impact

- Core: `core/src/object.rs` (`object_list`, `object_create`, generic move and rename), `core/src/page.rs` (`page_list` built on `object_list`), `core/src/tree.rs` and `core/src/view.rs` (default view lists every non-view object), `core/src/ui_settings.rs` (tree type filter), attachment creation.
- Desktop: `src-tauri` commands `object_list`, `object_create`, `object_move`, `object_rename`.
- UI: `src/lib/object-kinds/` (new), `PageList.svelte`, `WindowToolbar.svelte`, `PanelOverlay.svelte`, `ViewSwitcher.svelte`, `actions.ts`, `stores.svelte.ts`.
- e2e: desktop and phone specs for the New menu, object rows, the filter and view rename/delete.
