# Proposal

## Why

The sidebar views are still limited to notes and folders, their rows cannot be
reordered by dragging, and object context menus hide actions that exist
elsewhere. Links in rendered markdown have no address preview, and links with
the `tg://` scheme are silently swallowed instead of being handed to the
system handler (Paper Plane).

## What Changes

- A view node references any object of the vault (notes, canvases, databases,
  attachments, ontologies, memories, views), not only notes; the stored node
  kind becomes `object` while old `page` nodes keep loading.
- Rows in a view, folders included, can be dragged to any order, into and out
  of folders, and to the root, changing only the view file.
- The sidebar object context menu offers every object action: Open, Add to
  chat context, Copy link, Move to…, Rename, order actions, Add to view for
  any object, Remove from view in a view, and Delete.
- Hovering or focusing a link shows a small popover with its address.
- External links with `http`, `https`, `mailto`, `tel` and `tg` schemes open
  through the system default handler in the preview, agent chat, canvas,
  database cells and the global link guard; the Tauri opener scope and
  navigation guard allow `tg:`.
- A canvas opens in view mode by default, like a note's preview; the canvas
  zoom buttons work, and editing is entered with the same edit/preview toggle
  (`Ctrl+E` or the floating button). Viewer plugins can declare that they have
  an edit mode, leaving the other object types' edit details for later.
- A canvas opens in view mode by default, like a note's preview; the canvas
  zoom buttons work, and editing is entered with the same edit/preview toggle
  (`Ctrl+E` or the floating button). Viewer plugins can declare that they have
  an edit mode, leaving the other object types' edit details for later.

## Capabilities

### New Capabilities

- `external-links`: the link address popover and opening external link
  schemes, including `tg:`, through the system handler.
- `object-view-modes`: view mode by default for objects that have an editor,
  the canvas edit toggle and its working zoom controls.
- `object-view-modes`: view mode by default for objects that have an editor,
  the canvas edit toggle and its working zoom controls.

### Modified Capabilities

- `vault-views`: view nodes name any vault object, with validation, dangling
  references and membership triples covering all objects.
- `desktop-view-switcher`: drag-and-drop ordering of view rows (folders too),
  and object context-menu actions inside a view.
- `object-tree`: object row actions include Copy link, and Add to view for
  every object.

## Non-goals

- Custom handlers for other URI schemes or a scheme picker per link.
- Creating or renaming view folders from a context menu.
- Reordering inside a SPARQL query node's generated children.
- Changing the persisted label of an existing missing object node.
