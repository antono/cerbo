# Design

## Decisions

1. **One web view per open object, only when needed.** No web process starts
   until the first object of such a type is opened. Everything else stays GTK.
2. **A type is a folder.** The manifest is TOML, like Cerbo's other files:

   ```toml
   id = "kanban"
   label = "Kanban board"
   plural = "Kanban boards"
   class = "https://example.org/Kanban"
   file = "board.json"      # the object's data, beside meta.ttl
   empty = "{}"             # what a new object holds
   page = "index.html"
   editable = true
   ```

3. **Core has one variant for all of them,** carrying the type's id, instead of
   one variant per type. Listing, trash, history, git, links and the tree treat
   the data file as text and need no code per type.
4. **The page asks, Cerbo acts.** The page never gets a path or the daemon.

   | Call | Does |
   |---|---|
   | `cerbo.read()` | the data, its version, the mode and the theme |
   | `cerbo.save(data, version)` | writes; refused when the file changed since |
   | `cerbo.object(uuid)` | title, type and the start of the text of an object |
   | `cerbo.open(href)` | opens an object, or a web address in the browser |
   | `cerbo.pick()` | Cerbo's own object picker; answers a uuid |
   | `cerbo.on(event, f)` | `changed`, `mode`, `theme`, `flush` |

   `flush` is sent before the object is left, so that nothing unsaved is lost.
5. **The canvas keeps its own checks.** It saves through `canvas_edit`, so the
   rules of `canvas-object` (ids, unknown fields, one form) still hold.
6. **Colours and fonts come from libadwaita** as CSS variables, so that a page
   follows the dark style and the accent colour.
7. **The page has no network, no files and no other object's data** beyond
   `cerbo.object`. Files are served from the type's folder by an own URI scheme,
   under a strict content security policy, in an ephemeral session.
8. **A vault's type runs only after the person allows it on this device.** A
   synced vault can bring code of somebody else. The answer is kept outside the
   vault, with a hash of the folder; changed code asks again.

9. **The canvas keeps the web desktop's dialogs and picker.** One source for the
   whole editor is worth more than a native dialog around it. The header with
   the title stays GTK.
10. **The page is built once more, not changed.** `web-views/host/` replaces
    Tauri's calls and the app's store at build time; the components do not know
    where they run. What the page may ask is a fixed list in Rust, and the vault
    is always the open one.

11. **The page says what would be lost.** It reports unsaved changes, also text
    typed in a dialog that is not on the board yet. Leaving then warns first and
    leaves on the second try; quitting asks. A page that does not answer in ten
    seconds counts as not saved. A page whose process ended starts again when
    another canvas opens or with "Try Again".

## Measured

A canvas with 24 cards and 9 edges, a GTK window of 2560x1600 pixels at scale
1.67 on Wayland with a GPU, zoom 1.25, debug build:

| | |
|---|---|
| Ctrl+wheel zoom for 4 s | 63 frames a second, 95 % within 17 ms, longest 24 ms |
| Panning for 4 s | 62 frames a second, 95 % within 17 ms, longest 18 ms |
| Memory of the page's process | about 280 MB resident, much of it shared |
| The page | 627 kB of script, 84 kB of styles |
| The package with everything it needs | 1.5 GiB, 1.3 GiB before |

The web desktop was not measured beside it; the display's 60 frames a second
are the limit here.

## Found on the way

- Svelte Flow takes a bare number as padding for pixels, so `0.1` was none: a
  fitted board touched the edges, in the web desktop too. Now `5%`.
- A board was not fitted again when a panel opened beside it.
- A change was not saved when another program had brought back the version
  before the last save.
- After a failed save the reason was replaced by that of the failed read.
- Text typed in a card's dialog was lost without a word when another object was
  opened. The native desktop now warns; the web desktop still does not.
- The cards did not show a note's new text until the canvas was opened again.
- The GTK board could undo; the shared editor cannot.

## Alternatives

- **Repair the GTK board and keep two canvases.** No web engine, but new types
  still need Rust and a new release, which is the point of this change.
- **A native plugin interface (WASM drawing widgets).** Small, but nobody could
  write a view with ordinary HTML and JavaScript.
- **Types only in the application's settings.** Safer, but they would not
  follow the vault to other devices, and an agent could not add one to it.

## Risks

- Size and memory, measured in task 1 before anything else is built.
- Keys: the application's shortcuts and the page's must not both act.
- WebKit on Wayland with a GPU inside a GTK 4 window was not tried with a board.
- The e2e driver reads GTK widgets; it needs a way to ask the page.
