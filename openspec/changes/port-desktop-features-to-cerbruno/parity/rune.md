# Rune: a working guide for the port

How to build the rest of Cerbo's desktop UI in `cerbruno` with Rune.

**In short, for a non-technical reader.** Rune is the drawing library under
`cerbruno`. It already has ready-made parts for almost every screen Cerbo
needs. Five things are missing: showing web pages, showing PDF files on
Linux, putting arbitrary controls in the middle of an editable line, charts
other than lines and bars, and removing or moving a row in the tree. Each has
a workaround below.

**What this is checked against.** Rune revision
`81485f63ea61d5a818ba020873cd4478aef8242e`, by reading its source. Paths such
as `rune-el/src/el/pills.rs:369` are relative to `crates/` of a Rune checkout
at that revision (cargo keeps one under `git/checkouts`). Paths starting with
`cerbruno/` are ours. **Code samples were not compiled**: signatures were read
from the source, but expect to fix imports and lifetimes. Things that were not
confirmed are marked *unverified*. Section 9, "Tried", holds what was compiled
and run since; where it disagrees with the sections before it, it is right.

Two indexes in the Rune checkout find anything else quickly:
`docs/api-index.md` (core, with file and line) and `docs/kit-api-index.md`
(widgets, no lines). Many widget setters are made by macros and appear only
in the source (`[set] name(arg: Type) => ...`).

## 0. Cargo features to change first

`cerbruno/Cargo.toml` uses the default features of `rune` and `rune-kit`.

| Need | Feature | Default? |
|---|---|---|
| Open/save dialogs | `rune/native-file-dialog` (`rune/Cargo.toml:187`) | **no** |
| Rendered Markdown | `rune-kit/markdown` | **no** |
| Mermaid diagrams (implies `markdown`) | `rune-kit/mermaid` | **no** |
| Math blocks (implies `markdown`) | `rune-kit/math` | **no** |
| Snapshot, script and inspect flags in a **release** build | `rune/tooling` (`:162`) | **no**; debug builds have them through `devtools` |
| AVIF images | `rune/avif` | **no** |
| Desktop notifications | the separate crate `rune-notify`, same git revision | separate |
| Tables, node graph, menus, code editor, shell layout, sortable, zoom-pan, chart | `rune-kit/studio` | yes |
| X11, accessibility bridge, spellcheck, D-Bus, PNG/JPEG/GIF/WebP/SVG | `rune` defaults | yes |

All Rune crates must be pinned to the same revision. A new dependency means
regenerating lock files, so do this once, in the foundation step.

---

## 1. Structure of a big app

### 1.1 The rule that shapes everything

A view is `fn(&S, &mut Cx<S>) -> El`. **`El` is not generic**, but its
handlers are: `on_press(|s: &mut S, tx| ...)` is stored without its type and,
when it fires, casts the window's state back to `S`
(`rune-el/src/states.rs:89-107`). If `S` is not the window's **root** state,
it **panics** at that moment (`:180`), not at compile time.

So:

- a feature view may *read* any part of the state;
- every *handler* must name the root state type;
- there is no `El::map` or lens adapter. `Cx::retype` (`rune-el/src/runtime/cx.rs:404`)
  converts the context for a sub-view, **not** the handlers.

The kit's own widgets solve this with accessor closures, and so should we:

```rust
Tree::new(|s: &App| &s.sidebar.tree, |s: &mut App| &mut s.sidebar.tree, |n: &Node| &n.title)
```

Section 7 turns this into the pattern for separate crates.

### 1.2 State

One root struct with a struct per feature:

```rust
pub struct App {
    pub shell: Shell,        // panes, open tabs, dialogs, toasts
    pub worker: Worker,      // talks to core / cerboid
    pub sidebar: Sidebar,
    pub editor: Editor,
    pub search: Search,
}
```

- **Components with state of their own** are kit state structs you store:
  `TreeModel`, `TableState`, `GridEditState`, `SelectState`, `ComboboxState`,
  `PaneState`, `DatePickerState`, `NodeGraphState`, `ZoomPan`, `DiffState`,
  `TextEdit`. The view does not remember anything between frames for you.
- **Context values** (theme, language) can be passed down without parameters:
  `Cx::provide` / `Cx::provided` (`rune-el/src/runtime/cx/provided.rs:186,203`).
- **Messages.** There is no message enum: handlers mutate the state directly.
  For feature-to-shell requests, use a queue of events (section 7).

### 1.3 Overlays

Dialogs, menus and popovers are pushed into a list drawn above the page:

```rust
fn view(s: &App, cx: &mut Cx<App>) -> El {
    let k = Kit::neutral(cx.system_dark());
    let mut layer: Vec<El> = Vec::new();
    let body = shell::view(s, cx, &k, &mut layer);
    rune_kit::root(body, layer)
}
```

`root(base, overlays)` is in `rune-headless/src/lib.rs`. The present
`cerbruno/src/app.rs` `view` has no layer yet: this is the first refactoring.

### 1.4 Async work

The present worker (`cerbruno/src/worker.rs`) is the right shape: a thread, a
request channel, a reply channel, and a waker that makes the window run `poll`.

| Tool | Where | Use for |
|---|---|---|
| `AppSpec.setup: fn(&mut S, Waker)` | `rune-host/src/app/spec.rs` | give the waker to the worker |
| `AppSpec.poll: fn(&mut S, f64, &mut Tx) -> bool` | same | take replies and timers; return `true` **only** if something visible changed |
| `AppHandle<S>`: `Clone + Send`, `update(\|s, tx\| ...)` | `rune-host/src/app/handle.rs:268`; from `App::handle`, `rune-host/src/app.rs:750` | push a result from any thread, no channel |
| `rune::Latest<T>`: `debounce`, `request`, `take`, `cancel` | `rune-core/src/latest.rs:202` | search-as-you-type: only the newest answer counts |
| `rune::task::{spawn, spawn_background, spawn_after, serve}` | `rune-core/src/task.rs:173-231` | one-off threads and channel loops |

Never do file or socket work in a view or a handler: the window stops while
it runs. A subscription (daemon events) is a `task::serve` loop that calls
`handle.update(...)`.

### 1.5 Timers

`Tx::wake_at(due)` (`rune-el/src/el/tx.rs:579`) and `Tx::wake_after` ask for a
`poll` at that clock time. `cerbruno` already saves this way after typing.
Named timers that can be cancelled: `wake_at_key`, `wake_after_key`,
`cancel_wake` (`rune-el/src/el/tx/wake.rs:89,109,159`). Use `Tx::clock`, not
`Instant`, so tests can move time.

### 1.6 Shortcuts and focus

| Scope | API |
|---|---|
| Whole window, before any field | `App::on_key_capture(fn(&mut S, &KeyEvent, &mut Tx) -> bool)` `rune-host/src/app/options.rs:188` |
| Declarative, rebindable, with chords | `App::keymap(Keymap)` `rune-host/src/app/keymap.rs:15` + `El::on_action` `rune-el/src/el/handlers/keymap.rs:211` |
| One subtree | `El::on_key` `rune-el/src/el/focus.rs:258`; popups: `El::key_layer` `rune-el/src/el/focus/modal.rs:166` |
| A field, before the editor sees it | `El::on_input_key` `rune-el/src/el/input.rs:390` |
| System-wide | `App::global_shortcut("...", fn)` `rune-host/src/app/shortcuts.rs:18` (X11, or the Wayland GlobalShortcuts portal) |

Prefer the keymap: Cerbo has rebindable commands, and menus and tooltips can
show the same shortcut (`Tx::shortcut_label`).

```rust
let keymap = Keymap::new()                       // rune-el/src/input/keymap.rs:210
    .bind("mod+k", "palette.open")               // :222
    .bind_when("mod+b", "editor", "format.bold"); // :233
// in a view:
body.on_action_id("palette.open", |s: &mut App, tx| { s.shell.open_palette(tx); true })
```

An action handler is **focus-scoped**: it bubbles from the focused element to
the root, and stops at a modal. Put app-wide ones on the root element. Whether
they run when *nothing* has focus is *unverified*; if not, call
`tx.dispatch_action` from `on_key_capture`.

`mod` is Ctrl on Linux. In key events, `mods.cmd` means Ctrl on Linux
(`rune-core/src/keys.rs:103`), and Ctrl+K arrives as `Key::Command('k')`; test
it with `ev.is_command('k')` (`:481`).

Focus: `Tx::focus(key, ring)` (`rune-el/src/el/tx/focus.rs:62`),
`Tx::focus_when_shown` for something that is only now appearing,
`El::autofocus` inside a dialog. Return in a focused button does nothing
unless `.press_on_return()`; Space does press it.

### 1.7 Several windows

- `Tx::open_shared_window(SharedWindowSpec::new(key, title, size, view))`
  (`rune-el/src/el/tx/window.rs:794`, `rune-host/src/window/spec/shared.rs:168`):
  a second window on the **same** state with its own view. Right for "open in
  a new window". Two windows can then show one page: give each its own
  `TextEdit`, or allow only one editor per page.
- `Cx::window_key()` tells a view which window it draws.
- On Wayland a program cannot read or set its window position; only size is
  restored (`App::window_placement`, `rune-host/src/window/placement.rs:251`).

### 1.8 Traps

- **Keys.** `El::key` is the identity for state, tests and accessibility.
  Give every row its uuid, not its index. Test with `strict_keys(true)`.
- **Layout.** Nothing shrinks by default. A scrolling child needs
  `.grow(1.0).min_h(0.0)`. Text is one line until `.wrap()`.
- **`memo(id, version, || El)`** (`rune-el/src/memo.rs:695`) reuses a subtree
  while `version` is equal. A value used inside but absent from `version`
  gives a stale screen. Tests: `rt.verify_memos(MemoVerifyMode::STRICT)`.
- **Return** in a text field submits; a page editor needs
  `.return_inserts_newline(true)` (`rune-el/src/el/input.rs:235`).

---

## 2. Widgets

All kit widgets are re-exported by `rune_kit`; files below are in
`rune-kit-core/src/`. A builder ends with `.build(&k)` or
`.build(&k, &mut layer)`; state-bound ones with `.build(s, &k)`.

### 2.1 Overlays

| Need | Widget | Notes and limits |
|---|---|---|
| Dialog | `Dialog::new(key, title)` `overlays/dialog.rs:181`, setters `overlays/dialog/builder.rs` | `.open(b).child(el).footer(el).on_close(f)`; `build` pushes into the layer and returns nothing; traps focus |
| Menu | `Menu::new(key)` `overlays/menu/mod.rs:70`; `MenuItem::new(label)` `menu/item.rs:56` | icon, shortcut, danger, checked, submenu; `build` returns the trigger |
| Context menu | `context_menu(key, trigger, Option<PointerPress>)` `overlays/menu/mod.rs:57` | store the point from `El::on_secondary_press` (`rune-el/src/el/handlers/press_drag.rs:206`) |
| Menu bar | `Menubar` `overlays/menu/menubar.rs:277` | |
| Popover | `Popover` `overlays/popover_widget.rs:50` | trigger, rect or point anchor |
| Tooltip | `El::help(text)` `rune-el/src/el/help.rs:289`; rich: `HoverCard` `overlays/hover_card.rs:21` | |
| Toast | `Toast::new(key, title)` `overlays/toast/mod.rs:40`, `ToastRegion` `:481` | drawing only; `ToastStack` (`rune-headless/src/toast.rs:59`) is the timer state machine you drive from `poll` |
| Select | `Select::new(key, &options)` `overlays/select.rs:109` + `SelectState` | `on_choose(\|s, value, tx\|)` |
| Combobox, multi-select chips | `Combobox` `overlays/combobox.rs:507` | tags, types, link targets |
| Autocompletion popup | `PopupList::new(key, anchor)` `overlays/popup_list.rs:364` | `anchor_rect([f32; 4])` puts it at the caret (section 3); field keeps focus |

Native popup menus and a native menu bar **do not exist on Linux**
(`Tx::popup_menu`): always use the kit ones.

```rust
// state: menu: Option<(String, PointerPress)>
let row = context_menu("page-menu", row, s.menu.as_ref().map(|m| m.1))
    .item(MenuItem::new("Rename").on_select(|s: &mut App| s.start_rename()))
    .separator()
    .item(MenuItem::new("Delete").danger(true).on_select(|s: &mut App| s.ask_delete()))
    .on_close(|s: &mut App| s.menu = None)
    .build(&k, &mut layer);
```

### 2.2 Controls

| Need | Widget | Notes |
|---|---|---|
| Button, icon button | `controls/actions.rs:260`, `controls/actions/icon_button.rs:55` | always give an `IconButton` a label |
| Checkbox, switch, radio | `controls/checkbox.rs:18`, `switch.rs:8`, `radio.rs:261` | |
| Segmented control | `controls/segmented.rs:99` | |
| Labelled field with error | `Field` `controls/field.rs:73` | |
| One-line text | `TextInput` `controls/text_input/input.rs:18` | bind with `.on_edit(\|s\| &mut s.x)` |
| Several lines | `TextArea` `controls/text_input/area.rs:40` | grows by itself; Return submits by default (right for chat) |
| Page editor | `text_input(&TextEdit, TextStyle)` `rune-el/src/el/input.rs:101` | what `cerbruno` uses; section 3 |
| Find in page | `FindBar` `controls/find_bar.rs:306` | with `text_highlights` for matches |
| Date | `DatePicker` `controls/date_picker/mod.rs:62`, `DateField` `field.rs:31` | time fields too |
| Rebinding shortcuts | `ShortcutRecorder` `controls/shortcut_recorder.rs:20` | |

`TextEdit` (crate `rune-edit`) has undo groups (`history/edit.rs:420-459`),
several carets, `insert`, `set_selection`, and can import and export HTML
(`document.rs:133,202`), useful for rich paste.

### 2.3 Layout and shell

| Need | Widget | Notes |
|---|---|---|
| Sidebar + main + inspector | `SplitView` `shell/split.rs:167` with `PaneState` `shell/pane.rs:19` | resizable, collapsible; save width yourself |
| Two resizable panes | `SplitPane` `shell/split_pane.rs:180` | editor and preview side by side |
| Tabs of open pages | `TabStrip` `shell/tab_strip.rs:598`, `TabItem` `:125` | reorder, close, pin, tear out into a window |
| Docking | `Dock` `shell/dock.rs:69` | |
| Toolbar | `Toolbar` `shell/toolbar.rs:47` | |
| Own title bar | `App::titlebar(Titlebar)` `rune-host/src/app/options/window_policy.rs:135` + `WindowTitlebar::from_insets(cx.chrome_insets())` `shell/titlebar.rs:40` | `El::window_drag`, `El::window_resize`. Look on each Linux desktop *unverified* |
| Accordion | `containers/accordion.rs:156` | |

### 2.4 Data

**Tree** (`tree/view.rs:580`, model `tree.rs:76`). Has: virtual rows, keyboard,
multi-select, filter, sort, `reveal`, inline rename (`begin_edit`, `on_rename`),
`on_menu`, `on_background_menu`, `checkboxes`, `on_drag_payload`.

- **No remove and no move in `TreeModel`.** It has `insert`, `insert_branch`
  and `clear` (`tree.rs:125,146,155`). On a change, build a new model and put
  back expanded, selected and cursor. Do this in one shared helper.
- **Dropping is yours.** Rows start a drag; to accept one, attach the target
  to the row element with the `row_el` setter, and compute the place:
  `resolve_tree_drop(id, depth, is_branch, pointer_y, row_top, row_height, edge)`
  → before / into / after (`rune-headless/src/tree/builder.rs:46`).
  The helpers next to it, `can_drop_tree_node` and `resolve_tree_reparent`,
  need a `TreeState`, which `TreeModel` keeps private (`tree.rs:77`): check
  "not into its own child" ourselves by walking `TreeModel::parent`.
- In a sidebar put the tree in `Sidebar::body`, not `child`.

```rust
// source, on the Tree builder
.on_drag_payload(|_s: &App, id: &str| Some(DragPayload::new(PageDrag { uuid: id.to_owned() })))
// target, on any element (rune-el/src/app_drag/builders.rs:267,187)
el.on_payload_drop_as(move |s: &mut App, d: &PageDrag, at: PointerEvent, tx| s.drop_page(d, &target, at, tx))
```

**Tables.** `Table` (`containers/table/view.rs:733`, `TableState`
`containers/table/state.rs:280`, `TableColumn` `containers/table.rs:88`): for
reading and picking rows, 100,000 rows in Rune's own example. `EditableGrid`
(`containers/editable_grid/view.rs:31`): cell selection, inline editor,
validation, copy and paste of ranges. **Use `EditableGrid` for database
objects.** Undo is ours: each edit arrives in `on_commit_batch` with old and
new values (`:160`). A cell's own editor (select, date, checkbox) goes in
`cell_editor` (`:122`).

**Long lists:** `El::virtual_rows(count, estimated_height, key, build)`
(`rune-el/src/el/virtual_rows/builders.rs:108`), `virtual_grid` (`:204`).

**Reordering a flat list:** `SortableList` `sortable/list.rs:131`.

### 2.5 Documents and graphics

| Need | Widget | Notes |
|---|---|---|
| Rendered Markdown | `Markdown::new(src)` `markdown.rs:226` | links `on_link_tx` `markdown/links.rs:78`, right click `:166`, tasks `on_task_tx` `markdown/builder.rs:216`, images `markdown/image.rs:70`, own fences `markdown/renderers.rs:566`. Cerbo's wiki links and annotations are not standard: turn them into links first |
| Code highlighting | `Highlighter` `syntax.rs:322` | `shared_spans(..)` gives spans for `El::spans`, so it works inside the page editor too |
| Code editor | `CodeEditor` `code_editor/mod.rs:106` | gutter, folding |
| Diff | `DiffView` `diff/view.rs:284`, `DiffState` `diff/state.rs:185` | from two texts or a patch; right for git history and conflicts |
| Log with colours | `LogView` `ansi_log/virtual_view.rs:99` | agent tool output |
| Charts | `LineChart` `chart/line.rs:38`, `BarChart` `chart/bar.rs:25` | **only these two.** Pie and others: a mermaid fence, or draw with `Shape` |
| Canvas with nodes and edges | `NodeGraph` `node_graph/view.rs:45` | see below |
| Free pan and zoom | `Canvas` `zoom_pan/canvas.rs:38` | |
| Image viewer | `ImageZoom`, `Preview` `image_zoom/mod.rs:62,651` | |
| Loading images | `ImageCache::new(waker)`, `.file(path, size, scale)` `rune-image/src/cache.rs:297`, `cache/load.rs:491` | keep the cache in state; decodes off the UI thread |
| Icons | `Icon { name, view, body }`, `k.glyph` | port Cerbo's icons as SVG bodies |

**Canvas objects → `NodeGraph`.** `NodeGraphState` (`rune-headless/src/node_graph/state.rs:33`)
has nodes with position, size and parent, groups, edges with labels and
arrow markers, marquee, zoom and fit. `node_view(|node, ctx, k| El)` (`:219`)
draws any content; `on_change(|s, NodeGraphChange, tx|)` (`:261`) reports
moves with phases (save only the committed one), connects and removals.
Limits to check early:

- an edge joins **ports**, so give every node four ports (one a side);
- there is no resize change in `NodeGraphChange`
  (`rune-headless/src/node_graph/types.rs:688`): draw handles inside
  `node_view` and change the size yourself;
- `node_view` gets no app state: capture what it needs, and handlers inside
  still name the root type;
- `build(&state, viewport: [f32; 2], &k)` needs the measured size.

**PDF: missing on Linux.** `PdfPreview` exists, but outside macOS every call
returns `PdfPreviewError::Unsupported` (`rune-image/src/pdf/mod.rs:13-14`).
Best way: rasterise pages on the worker with a Rust or C PDF library and hand
RGBA bytes to `ImageCache::rgba` (`rune-image/src/cache.rs:411`), then use
`virtual_rows`. Cheapest: a card with "Open" → `Tx::open_path`.

### 2.6 The system

| Need | API | Notes |
|---|---|---|
| Copy | `Tx::copy` / `copy_rich` / `copy_image` / `copy_formats` `rune-el/src/clipboard/tx.rs:179,237,316,434` | files and own MIME types too |
| Read clipboard | `Tx::read_clipboard(\|s, content, tx\|)` `:556` | answers later |
| Paste into a field | `El::on_input_paste(\|s, content, tx\| -> bool)` `rune-el/src/el/input.rs:346` | `true` = handled; where a pasted image becomes an attachment |
| Files dropped from outside | `El::on_drop_files` `rune-el/src/el/drop.rs:489`; position with `Tx::drop_point` `:708` | |
| Drag out to another program | `El::drag_out` `rune-el/src/el/handlers/press_drag.rs:277` | |
| File dialogs | `Tx::open_file`, `open_files`, `open_folder`, `save_file` `rune-el/src/file_dialog/tx.rs:34,132,196,151` | needs the feature of section 0; uses the XDG portal, so a desktop without a portal gives an error: show it |
| Open a link | `Tx::open_url` `rune-el/src/el/tx/window.rs:342` | http, https, mailto, tel; returns a `Result`. Handle `cerbo:` links ourselves |
| Open or show a file | `Tx::open_path`, `reveal_path` `rune-el/src/open_path.rs:348,368` | |
| Notifications | `rune_notify::post(&Notification::new(id, title))` `rune-notify/src/lib.rs:240` | `false` when unavailable |
| Spelling | `El::spellcheck(true)` `rune-el/src/el/text/selection/field.rs:12` | Hunspell dictionaries must be found at run time |

### 2.7 IME and accessibility

- IME works in every `text_input` without extra code; the popup follows the
  caret. Do not commit a shortcut or autocompletion while composing.
- Kit widgets set their role. For our own elements: `El::role`, `El::label`
  (`rune-el/src/el/a11y/properties.rs:16,24`), and `Tx::announce` for results
  that appear without focus.
- On Linux the tree is on AT-SPI, and **`El::key` is the `AccessibleId`**
  (`rune-runtime-a11y/src/a11y/node.rs:510`, `rune-a11y/src/linux/interfaces/accessible.rs:54`).
- `rt.a11y_audit()` finds missing names; run it once per screen in tests.

---

## 3. Widgets inside the page editor

The page is Markdown text in one `text_input`. Three tools decorate it
**without changing the text**, so save, undo, copy and IME stay correct.

| Tool | Where | What it does |
|---|---|---|
| `conceal(ranges)` | `rune-el/src/el/text/spans.rs:65` | hides bytes; whole lines too |
| `replace_range(range, text)` | `:105` | draws other **text** in place |
| `line_widget_auto(at, child)` | `rune-el/src/el/pills.rs:392` | opens a full-width gap **below** the line with byte `at` and puts a real, clickable element in it |
| `line_widgets(iter)` | `:426` | many at once: use this one, it maps the text only once |
| `span_box`, `line_fills`, `spans` | `text/spans.rs:271,516,11` | chips, coloured lines, styles |

**The gap:** `El::inline` (`pills.rs:258`) puts an element *within* a line,
but only on read-only `text` and `rich`, and does nothing on `text_input`. The
only picture inside an editable line is a pill
(`pill_inline_image`, `pills.rs:224`), and pills need the rich `TextEdit`
model, where the text is not plain Markdown. So do not plan for inline
controls; use the recipes:

| Cerbo needs | Recipe |
|---|---|
| Image on its own line | conceal the source line (unless the caret is in it) + line widget with the image |
| Image within a sentence | keep the text styled as a link; show the image below the line |
| Task checkbox | `replace_range` of `[ ]` with a checkbox glyph + `on_input_press` that edits the byte |
| Table | conceal the source lines + line widget with a drawn table or `EditableGrid`; write commits back into the text |
| Mermaid, math, embeds, query blocks | the same: concealed source + line widget |
| Links, tags, annotations | conceal the markers, `spans` for the look, `on_input_press` for the click |

Rune tests the image case: source on the first line concealed, widget with a
fixed height at byte 0, the next line below it
(`rune/src/runtime/tests/line_widget.rs:354-369`), and automatic heights with
a table (`:445`). A **block of several lines** all concealed (tables, fences), and how
the caret enters and leaves it, is in section 9.

### Clicks

```rust
field.on_input_press(|s: &mut App, p: &InputPress, tx| {     // text/pills.rs:100
    let Some(link) = s.editor.link_at(p.offset()) else { return false };
    if !p.mods().cmd { return false }                        // a plain click places the caret
    s.open_link(link, tx);
    true                                                     // handled: the caret does not move
})
```

### Positions

| Question | API |
|---|---|
| Byte under a point (drop, hover) | `Tx::text_offset_at(key, x, y, \|s, Option<usize>, tx\|)` `rune-el/src/el/tx/pick.rs:363` |
| Box of a byte | `Tx::text_caret_geometry(key, byte, affinity, f)` `rune-el/src/el/tx/geometry.rs:45` |
| Boxes of a range (comment popover) | `Tx::text_range_rects(key, range, f)` `:91` |
| Caret now, in a view | `Cx::caret(key) -> Option<[f32; 4]>` `rune-el/src/runtime/cx.rs:785` |

The `Tx` ones answer through a callback after the handler. A concealed range
has no box.

### Autocompletion at the caret (`[[`, `/`, `@`)

```rust
if let (Some(q), Some(rect)) = (&s.editor.completing, cx.caret("editor")) {
    PopupList::<App>::new("complete", "editor")
        .anchor_rect(rect)
        .items(q.rows.iter().map(|r| PopupItem::new(&r.id, &r.title)))
        .active(Some(q.active))
        .open(true)
        .on_choose(|s: &mut App, id, tx| s.editor_complete(id, tx))
        .on_close(|s: &mut App| s.editor.completing = None)
        .build(&k, &mut layer);
}
```

Take Up, Down, Return and Escape in the field's `on_input_key` while the list
is open. `PopupItem` here is the kit's (`overlays/popup_list/row.rs:55`), not
the menu type with the same name.

---

## 4. HTML and web pages

**Rune has no web engine and no HTML renderer.** It can only *host* a window
that another library made: `El::native_view(&NativeView)`
(`rune-el/src/el/rare/native_view.rs:153`; limits written in
`rune-shell/src/native_view/linux/mod.rs`).

| | X11 / XWayland | Wayland |
|---|---|---|
| Mechanism | child window | `wl_subsurface` on Rune's own connection |
| WebKitGTK (what the old app uses) | possible | **impossible**: GTK opens its own connection |
| WPE WebKit, Servo | possible | possible by design, no ready glue |
| Partly scrolled off, or under a menu | clipped by window shape | **hidden completely** unless the engine crops itself |
| Keyboard | works | must be forwarded by us |

Recommendation, in this order:

1. **HTML attachments and web links:** a card with title and preview, and
   "Open in browser". No engine.
2. **HTML inside Markdown:** render the few safe tags the kit knows, show the
   rest as text.
3. **An HTML object that must be seen in the app:** a separate helper process
   with a normal WebKitGTK window. It works on both systems.
4. Embedding WPE is a project of its own; keep it out of this port.

---

## 5. Tests

### 5.1 Headless `Runtime`: most of our tests

`app(state).headless_runtime(size, Env::new(dark, scale))`
(`rune-host/src/app/headless.rs:25`) runs the real view, layout, focus and
input with no window and no GPU. `cerbruno/tests/app.rs` does this. `on_ready`
does **not** run; `headless_runtime_with_on_ready` (`:62`) runs it.

Files below are in `rune-runtime/src/runtime/`.

| Drive | Call |
|---|---|
| One frame, moving time | `rt.frame(dt)` `api/frame.rs`; `rt.clock()`, `rt.settled()`, `rt.wake_deadline()` |
| Click by key or by name | `rt.click(key)` `api/elements.rs:98`, `rt.click_by_role(role, name)` `:178` |
| Pointer, drag | `pointer_move/down/up(x, y)` `input/api.rs:59,98,99`; move in steps with a frame between them |
| Right click | `secondary_down`, then `secondary_up` `:209,214` |
| Middle, back | `button_down/up(x, y, PointerButton)` `:227` |
| Wheel, pinch | `wheel(x, y, dy)` `:157`, `wheel_xy` `:258`, `magnify_event` `:223` |
| Keys | `rt.key(KeyEvent { key, mods })` `:339` |
| Text, IME | `rt.ime(Ime::Commit(..))`, `Ime::Preedit(..)` `:344` |
| Paste | `rt.paste(text)` `:356`, `rt.paste_content(content)` `:360` (images, files, HTML) |
| Whole clipboard | `rt.use_clipboard(&MemoryClipboard)` `api/motion.rs:285`; the type is in `rune-transfer/src/clipboard/memory.rs:15` |
| Files from outside | `drag_files`, `drop_files(paths, Some((x, y)))` `input/api/surfaces.rs:21,30` |
| File dialogs | read `rt.file_dialog()`, answer `rt.resolve_file_dialog(Some(path))` `:219,232` |
| Links and files opened | `take_url_requests()`, `take_path_requests()` `api/motion.rs:376,419` |
| Resize, theme | `set_viewport(size, scale)` `api/frame.rs:429`, `set_system_dark(b)` |
| Closing | `request_close()`, `window_closed()` `api/host_ext.rs:628` |
| Second windows | `shared_window_keys()`, `with_window(key, \|rt\| ..)` `:412` |

| Look at | Call |
|---|---|
| Elements | `find_all_by_role(role, name)`, `find_by_role`, `elements()`, `element_details(key)` |
| Accessibility tree | `accessibility_json()`, `a11y_audit()`, `take_announcements()` |
| Tooltips | `help_regions()`, `help_tooltip()` `input/api/surfaces.rs:72` |
| Text positions | `text_caret_geometry`, `text_range_rects`, `text_offset_at` |
| State | `rt.state` |
| Paint commands, no GPU | `frame_snapshot(dt)` `api/frame.rs` |
| Mistakes | `verify_memos(STRICT)`, `strict_keys(true)`, `overflow_warnings()`, `duplicate_keys()` |

```rust
let r = rt.find_all_by_role("treeitem", "Plan 137")[0].rect;
let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
rt.secondary_down(x, y);
rt.secondary_up(x, y);
rt.frame(0.0);
rt.click_by_role("menuitem", "Rename");
rt.frame(0.0);
```

Worker threads are real: loop `frame` + short sleep until a condition, with a
time limit, as `Ui::until` in `cerbruno/tests/app.rs`.

**It cannot show:** pixels, the compositor (title bar, focus between windows,
real portals), a real input method, global shortcuts, notifications, hosted
native views, and start-up of the real binary.

### 5.2 Pixels

`cerbruno --snap out.png --theme dark --size 1100x760 --scale 1` draws without
a display but needs a Vulkan device (software Vulkan should do; *unverified*).
From Rust: `App::headless_stepper` (`rune-host/src/app/headless.rs:142`), then
`step_frame`, `read_rgba_buffer`. Use pictures for review, not as strict
checks: drivers differ.

### 5.3 The real program from outside

**`--inspect-socket PATH`, or `RUNE_INSPECT_SOCKET=PATH`**, is the replacement
for WebDriver. A JSON-RPC 2.0 server (one JSON a line) on a Unix socket only
the owner can open (`rune-devtools/src/tooling/inspect_socket.rs`).

- Works in debug builds, and in release builds only with `rune/tooling`. **Do
  not ship that feature:** it lets a local program drive the app. Give
  `cerbruno` a cargo feature such as `e2e = ["rune/tooling"]`.
- Alone it drives the **live window**; `--inspect-background` keeps the window
  from taking focus. With `--realtime` it runs **without a display** on an
  offscreen GPU (`rune-host/src/app/tooling_hooks.rs:718-748`).
- Methods (`inspect_socket/protocol.rs:64-81`): `hello`, `windows`, `tree`,
  `tree.diff`, `find`, `action`, `input`, `wait`, `snap`, `clock`,
  `window.resize`, `window.appearance`, `window.foreground`, `record.start`,
  `record.stop`, `capture.save`, `quit`.
- `input` takes script events (`rune-devtools/src/tooling/script.rs`): `click`,
  `double-click`, `secondary-click`, `drag`, `wheel`, `type`, `key`,
  `focus_key`, `ime`, `clipboard`, `paste`, `resize`, `file-dialog`. In `key`,
  `"cmd": true` is Ctrl on Linux.
- `wait` takes `key`, `text`, `idle` or `frame`: no sleeping in tests.
- The command `rune inspect --socket PATH tree|input|wait|snap ...` (crate
  `rune-cli`) does the same from a shell, and `rune inspect mcp` offers it to
  an agent. `App::inspect_socket` is for phones only; use the flag.
- `cerbruno/src/main.rs` ignores arguments it does not know, so the flag needs
  no code there.

The input is made inside the program: it does not test the compositor's own
event delivery. The second way in, AT-SPI (keys as `AccessibleId`), does not
either, but tests what a screen reader gets.

### 5.4 Suggested layers

| Layer | Runs | Covers |
|---|---|---|
| Unit | feature crate | parsing, state changes |
| Headless `Runtime` with a test vault | `cargo test` | every UI requirement: one test each |
| Inspect socket, `--realtime` | e2e job | start-up, daemon, save and reopen, two windows |
| Inspect socket, live window | e2e job with a display | a few smoke tests |

---

## 6. Theme and fonts

- `Kit::neutral(dark)` is what `cerbruno` uses. For Cerbo's own colours:
  `Kit::from_palette(PaletteSeed { bg, fg, accent })`
  (`tokens/palette.rs:96`), then set single tokens, then `k.legible_text()`.
- Groups: `k.c` colours, `k.ty` text styles, `k.radius`, `k.metrics` sizes,
  `k.elevation`, `k.glyph` icons. Full list: Rune's `docs/kit-theming.md`.
- **`Color` is linear light.** Enter design colours with
  `Color::srgb(0x1e2030)` or `rune::color::hex("#1e2030")`; raw `r/255`
  values look washed out.
- `KitTheme::new(|env: &KitEnv| ...)` (`tokens/theme.rs:133`) rebuilds only
  when dark mode, contrast or text scale changes. Keep it in state and use
  `cx.with_kit(&s.theme, |cx| ...)`, `cx.kit()`.
- Tokens the kit lacks (annotation colours, object types):
  `k.with_ext(CerboTokens { .. })`, `k.ext::<CerboTokens>()` (`tokens/ext.rs:181`).
- Light / dark / system: keep the choice in our settings; use
  `cx.system_dark()` for "system" and `Tx::set_color_scheme`
  (`rune-el/src/el/tx/window.rs:174`) for the window frame.
- Fonts: `rune::text::add_static_font(bytes)` before the app starts, names in
  `AppSpec.families: (sans, mono)`, change at run time with
  `Tx::set_font_families` (`rune-el/src/el/tx/appearance.rs:85`). Inter is
  embedded in Rune; `cerbruno` bundles IBM Plex Mono.

---

## 7. Features in separate crates

**Yes, with one condition from 1.1:** a feature's view must be generic over
the root state. Each feature crate owns a state struct and a trait that says
how to find it in the root and what it needs from the shell.

```rust
// crate cerbruno-kit: what every feature may ask of the shell
pub trait Host: 'static {
    fn open_object(&mut self, uuid: &str, tx: &mut Tx);
    fn toast(&mut self, text: String, tx: &mut Tx);
    fn send(&mut self, request: Request);          // to the worker
}

// crate cerbruno-search
pub struct Search { query: TextEdit, hits: Vec<Hit> }

pub trait HasSearch: Host {
    fn search(&self) -> &Search;
    fn search_mut(&mut self) -> &mut Search;
}

pub fn view<S: HasSearch>(s: &S, _cx: &mut Cx<S>, k: &Kit, _layer: &mut Vec<El>) -> El {
    let me = s.search();
    col()
        .key("search")
        .child(
            TextInput::new(&me.query)
                .on_edit(|s: &mut S| &mut s.search_mut().query)
                .on_change(|s: &mut S, _tx| {
                    let text = s.search().query.text.clone();
                    s.send(Request::Search(text));
                })
                .build(k),
        )
        .children(me.hits.iter().map(|hit| {
            let uuid = hit.uuid.clone();
            row()
                .key(format!("hit-{uuid}"))
                .role("button")
                .label(hit.title.clone())
                .child(text(hit.title.clone()))
                .on_press(move |s: &mut S, tx: &mut Tx| s.open_object(&uuid, tx))
        }))
}

/// Called by the app's `poll`; true when something visible changed.
pub fn receive(me: &mut Search, reply: SearchReply) -> bool { me.hits = reply.hits; true }
```

```rust
// crate cerbruno: composes
impl Host for App { /* shell */ }
impl HasSearch for App {
    fn search(&self) -> &Search { &self.search }
    fn search_mut(&mut self) -> &mut Search { &mut self.search }
}
// in the root view:
cerbruno_search::view(s, cx, &k, &mut layer)
```

Tests inside the feature crate use a small host and no other feature:

```rust
struct TestHost { search: Search, opened: Vec<String> }   // impl Host + HasSearch
// rune-runtime/src/runtime.rs:448; the view is a plain fn(&TestHost, &mut Cx<TestHost>) -> El
let mut rt = Runtime::new(state, view_fn, (400.0, 600.0), Env::new(true, 1.0));
```

Rules that keep parallel work apart:

1. Features never depend on each other, only on `cerbruno-kit` (traits,
   request and reply types, shared widgets, theme tokens).
2. A handler always names `S`, never the feature's struct. The compiler does
   not catch a mistake; a test that clicks it does.
3. Handlers are `'static`: clone ids into them.
4. Two mutable parts at once: `std::mem::take` the feature, call it with
   `&mut` host, put it back; or return a list of events for the shell.
5. Prefix element keys with the feature's name.
6. `AppSpec` fields (`view`, `poll`, `on_key`) are plain `fn` pointers in the
   app crate, so routing is written there by hand: `poll` sends each reply to
   its feature.

Generic views are compiled again in the app crate, so a change in a feature
still costs time there. With few people, **modules in one crate with the same
traits** give the same separation more cheaply; split later without rewriting.

---

## 8. What the foundation step must provide

1. Cargo features of section 0, with an `e2e` feature for the inspect socket.
2. `layer` and `rune_kit::root` in the root view.
3. `Host` trait: open an object, toast, confirm dialog, send to worker.
4. Worker that serves several features, daemon events included.
5. One keymap with command ids, used by shortcuts, menus and the palette.
6. `KitTheme` with Cerbo's tokens, icons and the light/dark setting.
7. A shared `ImageCache`.
8. A tree helper: rebuild keeping state, and drop handling.
9. Test helpers: a vault, `until`, click by role, right click, drag, and an
   inspect socket client.
10. (Done, see section 9.) Prototype before building on it: concealed multi-line block + line widget
    (section 3), and resizing nodes in `NodeGraph` (2.5).

---

## 9. Tried

Each answer below comes from a test that ran and stays, all on 2026-12-30.
Tests without a file name are in `cerbruno/crates/shell/tests/tried.rs`: copy
from there, not from the samples above.

**In short.** Every risky part can be built. Four of them need a detour:
opening a drawn table with the keyboard, resizing cards, joining edges to any
side of a card, and giving grids and trees a height.

### 9.1 Table or picture instead of its source lines

*Works*, with several concealed lines:

- Conceal from the line break **before** the block to the end of the block:
  `conceal(once(start - 1..end))`. Without that break an empty line stays.
- Put the widget on the line before the block:
  `line_widgets([(byte_of_that_line, LineWidgetHeight::Auto, el)])`.
- Conceal the block only while the caret is outside it. Putting the caret into
  it opens it, and moving away closes it.

*Does not work by itself*: Up and Down jump over a concealed block. *Chosen
way*: `on_input_key` for Up and Down on the line beside it, `edit.set_caret(..)`
into the block, and return `true`.

*Not tried*: a block that starts at byte 0, which has no line before it.

Tests: `a_block_of_several_lines_can_be_drawn_instead_of_its_text`,
`the_caret_jumps_over_a_drawn_block`,
`a_block_opens_when_the_caret_is_put_into_it`,
`a_key_can_open_a_block_instead_of_jumping_over_it`.

### 9.2 Cards and edges in `NodeGraph`

- *Works*: `NodeGraph` on a feature's state through a lens,
  `|s: &mut Shell| &mut s.get_mut::<T>().graph`.
- *Missing*: resizing. The graph has no event for a new size. *Chosen way*: a
  handle of our own inside `node_view` with `on_drag`. Divide `d.dx` and `d.dy`
  by `graph.scale()`, and keep the size at the start of the drag in `d.data_xy`.
  The card does not move meanwhile.
- *Limited*: an edge goes only from an output port to an input port. *Chosen
  way* to join any two sides: on each side an input port `to-<side>` and, at the
  same place and added after it, an output port `<side>`. The direction is kept.
  `set_allow_cycles(true)` is needed for an edge back.

Tests: `a_card_is_resized_by_a_handle_of_ours`,
`edges_join_any_two_sides_and_keep_their_direction`.

### 9.3 Fields and grids on a feature's state

- *Works*: `on_edit(|s: &mut Shell| &mut s.get_mut::<T>().edit)`, and
  `on_edit_opt` for a field that may be gone.
- *Works*: `EditableGrid`; `on_commit_batch` is one call for a typed cell and
  for a pasted block.
- *Trap*: a grid, and a tree, needs an explicit height on the built element.
  Without it the inside is 0 points high, rows are drawn but cannot be clicked,
  and Rune only warns on stderr.

Test: `a_grid_edits_and_pastes_cells_of_a_feature`.

### 9.4 Dropping rows of a tree

*Works*: `on_drag_payload` on the tree, `row_el(..)` with
`on_payload_drop_as(|s, &T, at, tx| ..)`, and
`rune_kit::headless::tree::resolve_tree_drop(id, depth, branch, at.y, 0.0, at.h, DEFAULT_TREE_DROP_EDGE_FRACTION)`,
which answers before, into or after. The keys of the rows are the node ids.

*Fixed by the kit*: icons of 16 px. `TreeItem::leading` takes the clicks on it,
so an icon there does not open the row. An icon does not inherit the colour of
its row; set it.

Test: `a_row_of_the_tree_can_be_dropped_into_and_beside_others`.

### 9.5 A list at the caret

*Works*: `PopupList` with `.anchor_rect(cx.caret("field")..)`, `.open(true)`,
`.active(..)`, `.items(..)` and `.on_choose(|s, id, tx| ..)`. The field keeps
the focus, and its `on_input_key` gets Enter and the arrows before the editor.
The element to look for in a test is `<key>-content`.

Test: `a_list_opens_at_the_caret_and_takes_keys_and_clicks`.

### 9.6 A place in the text, links and task boxes

- *Works*: `on_input_press` with `press.glyph_offset()`; for dropped files
  `tx.drop_point()` and `tx.text_offset_at(key, x, y, |s, at, tx| ..)`.
- *Works*: the kit's `Markdown` with `on_link_tx` and
  `on_task(|s, block, marker, checked| ..)`.

Tests: `a_press_and_a_drop_know_the_place_in_the_text`,
`links_and_task_boxes_of_the_preview_reach_a_feature`.

### 9.7 Height and focus

- There is no "at least as high as the parent" in one call. A child with
  `.grow(1.0)` in a scrolling column does it: it fills a short page and grows
  past it with a long one. Children do not shrink unless asked to (`.shrink()`).
  Tests: `a_click_below_a_short_text_goes_on_at_its_end` and
  `a_long_text_scrolls_to_its_end` in `crates/write/tests/editor.rs`.
- `.autofocus()` did not focus a field that takes the place of the button just
  clicked. `tx.focus_when_shown(key, true)` in the handler does. Test:
  `the_title_of_an_object_is_edited_in_its_header` in `crates/shell/tests/open.rs`.

### 9.8 The system

- *Works*: file dialogs and notifications in tests, without showing the person
  anything: `a_file_dialog_is_answered` and `a_notification_is_shown_and_clicked`
  in `crates/testkit/tests/ui.rs`.
- *Works*: a real window under Xvfb with software Vulkan, driven through
  `--inspect-socket` (`cerbruno/tests/smoke.rs`). The socket's `wait` with `key`
  or `text` needs no sleeps. A real mouse and keyboard (`xdotool`) work too.
- *Set it*: `App::app_id`. Without it the window reports itself to the desktop
  as "rune".
- *Not possible there*: moving, resizing and maximizing the window. Xvfb has no
  window manager.
- *Trap*: ending the process normally while a job is inside RocksDB crashes.
  `skip_destructors` in `backend` ends it without the destructors. Test:
  `crates/backend/tests/exit.rs`.

### 9.9 Building

- *Works*: `cargo nextest` with the `run.sh` runner.
- *Works*: a copy of the build directory (`cp -a`). Cargo compiled nothing
  again. The numbers are in section 2 of `design.md`.
- *Trap* of the copy: `env!("CARGO_BIN_EXE_<name>")` is compiled into a test, so
  a test from the copy starts the program of the original. Take
  `NEXTEST_BIN_EXE_<name>` from the environment, as `tests/smoke.rs` does.
