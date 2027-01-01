# Object types with an HTML and JavaScript view

## Why

Every object type is compiled into Cerbo: core knows exactly seven, and each
desktop has its own code to show them. A person or an agent cannot add a type.

`cerbo-gtk` also has a second canvas, written with GTK widgets, beside the
Svelte Flow editor of the web desktop. The two look and behave differently, and
every change to the canvas has to be made twice.

## What Changes

- An object type can be a folder with a manifest (`type.toml`), an HTML page and
  JavaScript. The page is both the view and the editor of the type's objects.
- `cerbo-gtk` shows such a page in a WebKitGTK view, inside its own window,
  header bar, tree, history and right panel.
- A small script interface connects the page to its object: read, save, theme,
  write or preview mode, open and pick objects. Nothing else is reachable.
- Types come from two places: those shipped with Cerbo, and `types/<id>/` in a
  vault, so they are synced with it and an agent can write one.
- The canvas becomes the first shipped type in `cerbo-gtk`: the editor of the
  web desktop, from the same source. The GTK board is removed.

## Capabilities

### New Capabilities

- `web-object-types`: type folders, their view, the script interface, trust.

### Modified Capabilities

- `object-types`: the table of seven built-in types is joined by a vault's own.

## Impact

- `core`: a type registry, objects of a vault's own types.
- `desktop/viewers`: the web view; the `canvas` module goes away.
- `src/lib/viewers/canvas`: built a second time as a page of its own.
- The decision "No web engine" of `port-desktop-to-relm4` no longer holds.
  Pages, trees, dialogs, databases and ontologies stay native.
- `cerbo-gtk` gains WebKitGTK as a dependency. The port counted about 834 MiB
  for it in the web desktop's install, and about 135 MB of memory for one page.

## Non-goals

- Moving any other native view to HTML.
- Vault types in the web desktop and on Android. Their objects are listed there
  and say which application opens them. A later change can add them.
- A catalogue or a download of types.
