# The native desktop

Cerbo's desktop on GTK 4, libadwaita and relm4: `cerbo-gtk`. It replaces the
Tauri app (`src-tauri/`, `src/`) when it can do the same; until then both are
built. What it must do is in `openspec/changes/port-desktop-to-relm4/`, how it
must look in `hig.md` there. `hig.md` wins over the inventory's looks.

## Commands

All from the repository root, in the dev shell (`devenv shell`).

| To | run |
|---|---|
| run the app | `cargo run -p cerbo-gtk` |
| run one area alone | `cargo run -p cerbo-ui-tree --example tree -- test-vault.cerbo` |
| test everything | `desktop/test.sh` |
| test one area | `desktop/test.sh tree` |
| run some e2e tests | `desktop/test.sh --e2e window hotkeys` |
| check the HIG rules | `desktop/hig-check.sh` |
| format | `rustfmt --config-path desktop/rustfmt.toml desktop/<crate>/src/<file>.rs` |

- `cargo run` opens a window on your display. The app uses your real vaults;
  an example works on a copy of the vault you name, in a temporary home.
- `desktop/test.sh` builds first, then runs. `cargo test -p cerbo-gtk-e2e`
  alone tests whatever was built last.
- At most three builds at a time on a machine: `desktop/test.sh` compiles through
  `scripts/build-slot.sh` with four jobs. Use it for a cargo command of your own,
  too (`AGENTS.md`, "Builds").
- `desktop/test.sh` builds `cerboid` and the scripted agent too and names the
  daemon in `CERBOID_BIN`.
- `cerbo-gtk --info` prints where Cerbo keeps things and which vaults it knows.

## Crates

| Folder | Crate | What is in it |
|---|---|---|
| `services` | `cerbo-services` | the backend, no GTK. `local/`: files, index, watcher. `daemon/`: `cerboid`, git, agents. `model/`: rules without files (tree order, drag and drop, links, autosave) |
| `base` | `cerbo-ui` | what every area shares: `AreaCx`, `AppMsg`, `AppState`, actions, dialogs, icons |
| `markdown` | `cerbo-ui-markdown` | Markdown parser, code colours, rendered view, diagrams |
| `shell` | `cerbo-ui-shell` | the window: header bars, panes, toasts, theme, zoom, About, shortcuts |
| `tree` `editor` `preview` `viewers` `knowledge` `vaults` `agent` | `cerbo-ui-<folder>` | one area each |
| `app` | `cerbo-gtk` | starts all of it; what is open (`navigation.rs`) |
| `driver` | `cerbo-test-driver` | the test socket, and the window for one area alone |
| `e2e` | `cerbo-gtk-e2e` | starts and drives the programs in tests |

Areas do not depend on each other. They meet in `cerbo-ui` only.

### What to know about the services

- Look into `cerbo_services::model` before writing a rule of your own.
- Core's types come through as they are; what the daemon answers is in
  `daemon/git_types.rs`. `SyncReport` and `CloneAnswer::Cloned` carry `notes`
  and `not_downloaded`: show both.
- `ImportProgress::fraction()` and `label()` are ready for a progress bar.
- `host_path_allow` answers a `warning` to show next to the folder.
- The daemon starts with the first call that needs it. The app makes that call
  when a vault opens and waits for nothing. An area alone (`Services::start_in`)
  only connects to a daemon that runs already.
- The vaults area calls `watch_remote_changes` once its notices can be shown:
  the daemon counts a change as announced when it was sent.
- The agent area keeps `AppState::daemon` current from `AppEvent::Daemon`.
- `vault_objects` is for `cerbo_ui_markdown::Context::new`; the lists in
  `AppState` do not say which attachments are not downloaded.

## An area

`launch(cx: AreaCx) -> Area` builds the widgets once, at start, and names the
slot of each:

```rust
Area::new(AreaId::Tree, move |msg| inbox.emit(Msg::App(msg)))
    .part_with(Slot::Sidebar, &tree_widget, HeaderItems::new().end(&filter_button))
    .part(Slot::Main(MainView::Trash), &trash_widget)
    .keep(controller)
```

The shell brings the frame; a part is only the content. Slots: `Sidebar`,
`SidebarTitle`, `SidebarFooter`, `Main(view)`, `Panel(tab)`, `Banner`, `Cover`. A part shows itself when `AppState` says so: `Change::Main` tells you
that another object is open, not that your widget is new.

## Message flow

```text
 widget ──Msg──> component ──cx.ask / cx.write──> Services (background)
                    ^                                  │
                    └────────── Msg::Answer ───────────┘

 component ──cx.send(AppMsg)──> app ──AppMsg::owner()──> inbox of one area

 Services ──AppEvent──┐
 AppState changed ────┼──> EventBus ──News──> every subscriber
 selection changed ───┘
```

- **A request** (`AppMsg`) has exactly one owner, who acts. To add one: a
  variant, a line in `AppMsg::owner`, the handling in the owner's inbox.
- **News** has no owner. Hear it with `cx.events.subscribe` and keep the
  `Subscription` in the model; dropping it ends the news.
- **`AppState`** holds what several areas need. Everybody reads it; each part is
  changed only by the area named in `Change`. Never hold `cx.state.read()`
  while you change the state or set a widget property that has a handler.
- **`cx.ask`** is for questions. The answer is dropped when another vault was
  opened meanwhile. **`cx.write`** is for changes: they run in the order they
  were made and always answer. **`cx.wait`** is `ask` as a future.
- Services block. Never call them on the GTK thread.

`base/examples/flow.rs` is the whole pattern in one small component, and
`e2e/tests/flow.rs` tests it. Copy it to start.

## What opens, and leaving it

`desktop/app/src/navigation.rs` does these one after the other:

1. At start the vault list is read; then the link of the command line opens with
   its vault, or the last vault. The object is the one open last, else "Index",
   else the first page; an empty vault gets an "Index" page.
2. A vault opens through the vaults area: `OpenVault` asks what must be asked
   (not fetched, old layout, folder name), then sends `EnterVault`.
3. Before another object or vault opens, and before the end, `cx.leave` runs the
   hooks: the editor saves, the vaults area commits. Areas are launched in the
   order they save. A hook answers `Err(text)` when it failed and `Err("")` when
   it asked the person and they stay. At the end a failure becomes the question
   "Quit Without Saving?".

A second start with a link hands it to the first process and ends. Without a link
it opens a window of its own; links and clicks on notifications go to the first.

## Actions, menus, hotkeys

`base/src/actions/table.rs` lists what the person can do. An action has an id,
a label, an icon, a condition, hotkeys and the `AppMsg` it sends. Menus, header
buttons, the shortcuts dialog and the command palette are made from it.

- Add your own in `launch` with `cx.actions.contribute`.
- Each action is the `GAction` `win.<id>`.
- `actions::live_menu` makes a `GMenu` whose labels follow the state;
  `widgets::action_button` and `widgets::menu_button` make the buttons. An action
  with `pressed` gets a toggle button.
- A menu about one row is not made of app actions: give the row its own
  `gio::SimpleActionGroup`.
- Keys a widget handles itself (arrows in the tree) go into the shortcuts dialog
  with `cx.actions.contribute_help`.

### Hotkey conflicts

Today's hotkeys win over GNOME's standard ones.

| Key | Standard | Here |
|---|---|---|
| Ctrl+F | find in the page | search the text of all pages; in an editor or viewer with a find bar of its own, that one takes the key first |
| Ctrl+W | close the tab or window | quits, as Ctrl+Q: there is one window |
| Ctrl+T | new tab | light or dark style, as today |
| Ctrl++ and Ctrl+- | zoom | Ctrl+Shift+= and Ctrl+Shift+-, as today |
| F9, Ctrl+?, Ctrl+comma, F10 | sidebar, shortcuts, preferences, menu | the same, next to today's keys |

## Dialogs, toasts, banners

| For | use |
|---|---|
| a form, a picker, settings of one thing | an `AdwDialog`, shown with `cx.dialogs.present("commit-dialog", &dialog)` |
| something that cannot be undone | `cx.dialogs.ask(Question::new(..).destructive())` |
| something that can be undone | do it, then `cx.toast(Toast::new("…").undo(AppMsg::…))` |
| a state that lasts | an `AdwBanner` in `Slot::Banner` |
| something with several lines or buttons that stays | `cx.notices.show(Notice::new("sync", "3 new commits on main")…)` |
| settings | a page in Preferences: `cx.preferences.contribute` |
| pasted files or a picture | `clipboard::pasted(&widget.clipboard()).await` |
| a file or folder | `cx.pick(Pick::new(What::Folder, "Add Vault")).await` |
| someone who is not looking | `AppMsg::Notify` (a `GNotification`) |

Never call `dialog.present` yourself: the hotkeys would not know about it.

## Names

Tests and CSS find widgets by name (`set_widget_name`).

- The root of a part: `area-<area>-<what>` (`area-tree-sidebar`).
- A dialog: `<what>-dialog` (`commit-dialog`).
- A control: `<where>-<what>` (`header-search`, `commit-message`).
- A row: `<what>-<uuid>` (`tree-row-<uuid>`). Never an index.
- lower case with hyphens, unique in the window while it is shown. Give a name
  to everything a test presses or reads; leave the rest without.

## Looks

- Colours only from libadwaita variables; style classes before own CSS. Own CSS
  is added with `style::add(include_str!("tree.css"))` in `launch`.
- Icons by meaning from `cerbo_ui::icons`: use a name that is there first; `base/data/icons/README.md` says how
  to add one.
- Lengths in CSS in `rem`, `em` or `pt` where they belong to text: the interface
  zoom scales these and not `px`. Own drawing multiplies with `cx.scale.zoom()`.
- Header Capitalization for buttons, menus and titles; sentences for the rest.
- An exception `desktop/hig-check.sh` should accept says why, at the end of the
  line or on the line before: `// hig: the one window`.

### Own widgets

A widget of our own needs a reason. Add yours here.

| Widget | Crate | Why no widget of libadwaita or GTK does it |
|---|---|---|
| `Picker`, `ChoiceList` | `cerbo-ui` | `GtkDropDown` cannot keep the focus in the entry, rank by what is typed, or show groups and marks |
| `DiffView` | `cerbo-ui` | nothing shows a text with its removed and added words; a `GtkTextView` inside |
| `SizeBar` | `cerbo-ui` | `GtkLevelBar` has one value, not parts |
| the bar of a temporary object | `cerbo-ui-tree` | an `AdwBanner` has one button; this state has two ways out, Save to Vault and Discard, and neither may hide in a menu |
| `NoticeList` | `cerbo-ui` | an `AdwToast` has one line and one button, an `AdwBanner` is one state of the window |
| `PageText` | `cerbo-ui-markdown` | the page itself: a `GtkTextView` that also draws the bars of quotes, tells its children the width of the column and moves the focus from link to link |
| `Fit` | `cerbo-ui-markdown` | a table or picture inside the text must be as wide as the page, which `GtkTextView` does not tell its children |
| `Paint` | `cerbo-ui-markdown` | a `GtkPicture` ignores the zoom of the text |
| `TableGrid` | `cerbo-ui-markdown` | `GtkColumnView` cannot wrap cells to a natural column width or be as tall as its rows |
| `Graph` | `cerbo-ui-viewers` | the schema of an ontology: classes on a plane with the lines between them, laid out by the program |

### Views made of HTML

The canvas is the web desktop's own editor (`src/lib/viewers/canvas`), built as
a page of its own from `web-views/` and shown by WebKitGTK
(`desktop/viewers/src/web`), so both desktops have one canvas.

- `bun run build:web-views` (dev shell) builds the pages into
  `build-web-views/`; `desktop/test.sh` does it by itself. The program looks in
  `$CERBO_WEB_VIEWS`, then in `share/cerbo-gtk/web-views` beside its `bin`, and
  a debug build also in the checkout.
- `web-views/host/` stands in for Tauri: a component calls `invoke` as always,
  and `CanvasView` answers by name. A new call needs an arm in
  `web/canvas.rs`; the page can reach nothing else.
- WebKit starts with the first canvas that is opened, not with the program.

### The Markdown view

- `MarkdownView::new(name, kind, on_event)`, then `set_context` and `open`;
  `set_text` for a changed text of the same page. Keep the `MarkdownView` as
  long as its widget is shown.
- `Context::new(vault, &services.vault_objects(vault)?)`; then fill in `prefixes`
  and the page's `assets` folder.
- `ViewEvent::Task`: change the text with `toggle_task`, then `set_text`; the
  editor's text changes with `AppMsg::ReplaceText`.
- The editor draws with `Live` and `Overlays`; call `Overlays::set_room` when the
  width or the zoom changes, and keep each `TableGrid` as long as its widget.
- `cargo test --release -p cerbo-ui-markdown --test view -- --measure` measures
  large pages.

## E2e tests

A test starts the real program with an X server, a D-Bus session, a home and
XDG directories of its own, presses real keys and reads the widget tree through
a socket. It cannot see your display, vaults or daemon, and tests run side by
side.

```rust
use cerbo_gtk_e2e::*;
use serde_json::json;

#[test]
fn a_page_is_renamed() {
    let app = Setup::new().vault().start();      // a copy of test-vault.cerbo
    app.wait_state("open", &json!(TEST_PAGE));   // a field of AppState::summary
    app.key("ctrl+e");
    app.click("page-menu");
    app.click_text("Rename…");
    app.type_text("Page 137\n");
    app.gone("rename-dialog");
    app.as_phone();
    app.expect_on_screen("page-menu");
}
```

- Files go into `desktop/e2e/tests/<area>.rs` or `<area>_<topic>.rs`;
  `desktop/test.sh <area>` runs all of them.
- An area alone: `Setup::new().program(Program::Example("tree")).arg("<vault>")`.
- `get`, `click`, `wait_state` and `gone` wait by themselves. Never sleep.
- Every view is also tested `as_phone()`; `SMALLEST` is the least the HIG allows.
- What the tree cannot tell (the caret) is a probe:
  `cerbo_test_driver::register_probe("editor", …)`, `app.probe(..)`.
- Elements of a web page with a `data-testid` are in the tree like widgets; one
  in a card has the card's id at its end: `canvas-card-t1`.
- `app.start_again(&["cerbo:///…"])` starts the program once more;
  `app.copy("text/uri-list", …)` copies as another program does.
- `Setup::picks` answers file dialogs, `add_page` and `git` prepare a vault.
- `app.screenshot("name.png")` writes to `target/debug/shots/`. Look at every
  view light and dark, wide and narrow.
- A failed test prints the program's log.

## Dependencies

External crates are pinned once, in `[workspace.dependencies]` of the root
`Cargo.toml`; a crate says `name.workspace = true`.

**After every change to a dependency look at `spareval` in `Cargo.lock`:**

```sh
grep -A30 'name = "spareval"' Cargo.lock | grep sha2      # must say 0.10.9
```

`spareval` (SPARQL, in `cerbo-core`) accepts a range of `sha2` versions but
compiles only with 0.10. The lockfile also holds a newer `sha2`, and cargo may
move `spareval` to it when it resolves again; then `cerbo-core` does not build.
To put it back, write `"sha2 0.10.9"` into that entry and build with `--locked`.

The GTK 3 app and the GTK 4 app share the lockfile but never a build: build with
`-p`. A plain `cargo build` in the root builds the old crates only.
