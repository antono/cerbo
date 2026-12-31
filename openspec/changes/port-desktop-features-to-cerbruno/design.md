# Design

## Context

How `cerbruno/` grows from a prototype (a tree and one editor) to the old desktop app, built by eight engineers at the same time in one checkout. See `proposal.md` for why, and `specs/native-desktop-ui/spec.md` for what it must do.

**In plain words.** The app becomes a frame with sockets. The frame (window, toolbar, dialogs, keyboard, file access) is built first and then frozen. Every feature is a separate plug that fits a socket, so eight people can each build a plug, and a half-built plug never stops the others from working.

Constraints:

- `core` and `cerboid` already do everything that is not drawing, and the old app keeps using them unchanged.
- [Rune](https://github.com/anomalyco/rune) is pre-release and pinned to one commit.

Conventions here:

- Ids such as `tree-15` are the entries of `parity/*.md`. There are 459 with scope UI. 30 of them were added on 2026-12-31, for what the old app does although no spec asks for it. SHARED entries are done by `core` or `cerboid`; do not break them.
- Rune paths are relative to `crates/` of the pinned revision.
- Sections 2 to 6 describe what is built. Where a comment in the code says more, the code is right. Sections 7 and 8 say how the work was divided.
- What was tried of Rune, and the way chosen each time, is in `parity/rune.md` under "Tried".
- 137 is the example number.

## Goals / Non-Goals

**Goals:**

- Eight packages that can be built and tested at the same time without waiting for each other.
- At least 414 of the 459 UI entries of `parity/*.md` covered by a passing test; 447 are planned, and the last full run covered all of them.
- A median under 8 ms per key in a page of 200 KB.

**Non-Goals:**

- Sharing code with `src-tauri`. Its logic is copied and goes away with the old app.
- A plugin interface for other people. `Plugin` (3.1) is only how our own crates meet.
- A layer over Rune. Feature crates use its widgets directly.
- The ids of section 9, among them links by title: `[Text](cerbo:///<uuid>)` is the only internal link.

## Decisions

The numbered sections are referred to from the tasks and the code; keep their numbers.

### 1. Main decisions

| # | Decision | Reason |
|---|---|---|
| 1 | One concrete root state, `Shell`, in a base crate. No generic `Host` traits | Rune casts every handler to the root state type at run time and panics on a mismatch. With one concrete type the compiler checks it |
| 2 | One crate per work package. A feature crate depends only on foundation crates, never on another feature | `cargo test -p cerbruno-tree` does not compile the other features, so their broken code cannot stop it |
| 3 | Features are plugged in as data: `static PLUGIN: Plugin`, made of `fn` pointers | The app crate is a list of eight names. Nobody edits a shared file to add a view, a command or a tab |
| 4 | Background work is a closure passed to `spawn`, not a variant of a shared `Request` enum | A shared enum would be edited by everybody |
| 5 | All manifests, `Cargo.lock` and foundation crates are frozen before the parallel part | One broken manifest breaks every crate of the workspace |
| 6 | Pages, trees, databases, canvases and the index go through `core` in our process. Agents, git, approvals and temporary objects go through `cerboid` | The same split as the old app. Notes stay usable without the daemon |
| 7 | No change to `core`, `cerboid`, `cli` or `src-tauri` | None is needed (section 4.6). Their tests keep their meaning |
| 8 | The text of the open page belongs to the shell (`Doc`), not to the editor crate | Writing, reading, outside changes, the outline and the agent all need it |

This replaces section 7 of `parity/rune.md`, which proposed views generic over the root state.

### 2. Crates and owners

`cerbruno/` stays a Cargo workspace of its own (design D1 of the archived change).

```
cerbruno/
  Cargo.toml  Cargo.lock  run.sh  parity.toml      frozen
  src/main.rs                     flags and a link given at start
  src/lib.rs                      the list of plugins, also for the whole-app tests
  tests/                          whole-app and smoke tests
  crates/
    backend/    cerbruno-backend  vaults, files, index, watcher, daemon link; no Rune
    shell/      cerbruno-shell    root state, plugin contract, frame, Doc, theme, widgets
    testkit/    cerbruno-testkit  vaults, daemon, remotes, agents, UI driver, coverage
    tree/  write/  read/  find/  vaults/  data/  agent/  git/      one per package
```

```
 backend ◄── shell ◄── testkit          the foundation
                ▲          ▲ (dev-dependency only)
                └── tree, write, read, find, vaults, data, agent, git
                                   ▲
                               cerbruno (binary)
```

| Files | Owner |
|---|---|
| `Cargo.toml`, `Cargo.lock`, `.cargo/`, every crate's `Cargo.toml`, `parity.toml`, `devenv.nix` | foundation, then the integrator |
| `crates/backend`, `crates/shell`, `crates/testkit` | foundation, then the integrator |
| `crates/<package>/src/**`, `crates/<package>/tests/**` | that package |
| `src/**`, `tests/**` | integrator |
| `openspec/changes/port-desktop-features-to-cerbruno/**` | integrator |

#### Rules of the shared checkout

1. Write only inside your own crate. If the foundation lacks something, ask the integrator. Until it is there, write a private helper in your crate.
2. After the freeze the foundation only gains things. Renaming or changing a public item needs a word to all eight first, and the integrator runs `cargo check --workspace` before saving the change.
3. Only the integrator builds, see below. Always pass `--locked`, and `-p <crate>` where one crate is enough. Never run `cargo add`, `cargo update`, or `cargo fmt` without `-p`: `cargo fmt --all` also reformats `core` and the other crates of the old app.
4. Format your crate with `cargo fmt -p <crate>`; do not reformat others.
5. No `git stash`, `checkout`, `reset`, `add` or `commit`: the working tree and the index are shared.
6. Prefix element keys with the crate name: `tree-row-<uuid>`, `git-commit-body`. The test driver stops at a key with such a prefix that is used twice.

Every crate exists and compiles from the start, as an empty plugin. The binary builds only when all eight compile, and only the integrator needs that during the parallel part.

#### One build at a time

Eight people with a build directory each was the first plan. It is given up: linking takes about 2 GB per process, and several builds at once used up the memory of the machine. The rule is now the one of `AGENTS.md`, "Builds":

- **One build on the machine at a time**, queued with a lock. Whoever only edits, such as a subagent, never compiles; the integrator builds once after the edits are in.
- **At most 4 jobs**, `CARGO_BUILD_JOBS=4`.
- **One build directory.** Builds of this change use `target/foundation`, which is already filled. The programs of the main workspace stay in `target/daemon` (6.2), because they are built with other features. Do not make new directories: each one builds all dependencies again. The directories `target/<package>` are left from the parallel part, and nothing uses them any more.

```bash
# in the dev shell, inside cerbruno/
export CARGO_TARGET_DIR=$PWD/target/foundation CARGO_BUILD_JOBS=4
flock /tmp/cerbo-build.lock cargo check --workspace --all-targets --locked     # first: it links nothing
flock /tmp/cerbo-build.lock cargo nextest run --no-run --workspace --locked
cargo nextest run --workspace --locked
```

The last command compiles nothing any more, so other builds need not wait for the tests.

### 3. The shell and its contract

All of this lives in `cerbruno-shell`. `El`, `Cx`, `Tx`, `KeyEvent`, `TextEdit` and `App` are Rune's.

#### 3.1 Plugin

```rust
pub type View = fn(&Shell, &mut Cx<Shell>, &mut Vec<El>) -> El;   // the Vec takes overlays

pub struct Plugin {
    pub name: &'static str,
    /// Insert the feature's state and register its services.
    pub init: fn(&mut Shell),
    pub actions: &'static [Action],
    pub parts: &'static [Part],
    pub viewers: &'static [Viewer],
    pub tabs: &'static [Tab],
    /// Dialogs and popups, drawn above everything.
    pub overlay: Option<fn(&Shell, &mut Cx<Shell>, &mut Vec<El>)>,
    pub on_event: Option<fn(&mut Shell, &Event, &mut Tx)>,
    /// Keys no action claimed, while no text field has the focus.
    pub on_key: Option<fn(&mut Shell, &KeyEvent, &mut Tx) -> bool>,
    /// Called on every poll with the clock; true redraws.
    pub tick: Option<fn(&mut Shell, f64, &mut Tx) -> bool>,
    pub flush: Option<fn(&mut Shell, &mut Tx) -> Flush>,
}
impl Plugin { pub const EMPTY: Plugin = /* does nothing */; }

pub fn app(shell: Shell) -> rune::App<Shell>;
```

```rust
// crates/tree/src/lib.rs
pub static PLUGIN: Plugin = Plugin {
    name: "tree",
    init: |s| s.insert(TreeState::default()),
    actions: ACTIONS,
    parts: &[Part { place: Place::Sidebar, order: 20, when: |_| true, view: sidebar }],
    on_event: Some(on_event),
    ..Plugin::EMPTY
};

// src/lib.rs
pub static PLUGINS: &[&Plugin] = &[
    &cerbruno_tree::PLUGIN, &cerbruno_write::PLUGIN, &cerbruno_read::PLUGIN, &cerbruno_find::PLUGIN,
    &cerbruno_vaults::PLUGIN, &cerbruno_data::PLUGIN, &cerbruno_agent::PLUGIN, &cerbruno_git::PLUGIN,
];
```

#### 3.2 Places, viewers, tabs, actions

```rust
pub enum Place { ToolbarStart, ToolbarEnd, Sidebar, SidebarFoot, AboveMain, OverMain, RightPanelHead }

pub struct Part { pub place: Place, pub order: i16, pub when: fn(&Shell) -> bool, pub view: View }

pub struct Viewer {
    pub id: &'static str,
    /// How well it shows the target; the highest wins, `None` is "not at all".
    /// Also asked before the target is open, to learn whether it can be: look at
    /// the target, and at a page with `Shell::doc_for`.
    pub fits: fn(&Shell, &Target) -> Option<u8>,
    pub view: View,
    pub header: Option<View>,
    /// The tabs that make sense beside it. Without any, there is no right panel.
    pub tabs: &'static [&'static str],
}

pub struct Tab {
    pub id: &'static str,                      // as stored in ui.toml: "links", "agent", ...
    pub title: &'static str,
    pub icon: &'static Icon,
    pub order: i16,
    pub badge: fn(&Shell) -> Option<Badge>,
    pub view: View,
}
pub struct Badge { pub kind: BadgeKind, pub label: String }    // Count(n) or Dot(Good | Busy | Attention | Off)

pub struct Action {
    pub id: &'static str,                      // ids of src/lib/actions.ts
    pub label: fn(&Shell) -> String,
    pub icon: &'static Icon,
    pub icon_now: Option<fn(&Shell) -> &'static Icon>,   // instead, if it changes with the state
    pub synonyms: &'static [&'static str],
    pub keys: &'static [Chord],
    pub when: fn(&Shell) -> bool,
    pub over_dialogs: bool,                    // also while a dialog is open, unless it is a question
    pub outside_text: bool,                    // its keys belong to the text field that has the focus
    pub destructive: bool,                     // red
    pub hidden: bool,                          // not in command mode
    pub place: Option<ToolbarSpot>,
    pub run: fn(&mut Shell, &mut Tx),
}
impl Action {
    pub const EMPTY: Action = /* always available, no keys, no button */;
    pub fn icon(&self, s: &Shell) -> &'static Icon;      // the one to draw
}

/// Each with its order there; the numbers already taken are in the comments of the code.
pub enum ToolbarSpot { Start(i16), End(i16), NewMenu(i16), PageMenu(i16), MoreMenu(i16) }
```

The shell draws the toolbar, the menus, command mode and the help list from `Action`, and routes keys through one `App::on_key_capture`. On Linux Ctrl arrives as `mods.cmd`. A `Chord` is made with `ctrl('t')`, `ctrl_shift('p')`, `alt(..)` or `key(..)`; keys that type something else in another layout, such as `Ctrl+\` and `Ctrl+Alt+1..5`, compare the place on the keyboard (`ctrl_place`, `ctrl_shift_place`, `ctrl_alt_place`). Letters work in a non-Latin layout too. The whole-app test `no_two_actions_share_keys` fails if two actions share a chord.

The shell's own actions are `panel.left` (Ctrl+\), `panel.right` (Ctrl+Shift+\), `panel.right.<tab>` (Ctrl+Alt+1 to 5), `nav.back` and `nav.forward` (Alt+Left, Alt+Right), `theme.toggle` (Ctrl+T), `view.zoomIn`, `view.zoomOut` and `view.zoomReset` (Ctrl+Shift with =, - and 0) and `app.quit` (Ctrl+Q). `page.mode` (Ctrl+E) belongs to its feature.

A page has two viewers, `write` and `read`. Their `fits` looks at `s.mode()`, so changing the mode is all it takes to switch.

- **The app starts in Read**, as the old app does. Only where no plugin has a viewer named `read`, such as in a test of `write` alone, it starts in Write. A test that types into a page of the whole app switches first.
- The mode belongs to the app, not to the page: it stays when another object opens and is not stored. A page the person just created opens in Write.
- `write` makes `page.mode` (Ctrl+E and the round button) available for pages and canvases. `i` starts writing in a page, Escape goes back to reading.
- A canvas follows the same mode: `data` only reads it and hears `ModeChanged`. A database is always editable.

For anything that is not a page, `object_header(s, cx, buttons)` is the header: icon, title that is edited in place, and "Open in the default application" for an attachment.

`Shell::open` decides by the kind of the object:

| Object | What happens |
|---|---|
| a viewer fits it | it opens there |
| a View | `Event::ShowView`; the main area keeps what it shows |
| an attachment without a viewer, such as a PDF | its file opens in the system's program; this is no step in the history |
| any other without a viewer | it opens, and the main area says that cerbruno cannot show it |
| unknown, also after reading the objects again | an error message, and what was open stays |

A diff belongs to an object where it can: `Target::uuid` gives it for a commit, for uncommitted changes and for texts that name one (`DiffSource::Given { object, .. }`). So the right panel and the marked row of the tree stay with the object while its diff is shown.

#### 3.3 Shell

```rust
impl Shell {
    pub fn new(backend: Backend, plugins: &'static [&'static Plugin], start: Start) -> Shell;
    pub fn plugins(&self) -> &'static [&'static Plugin];
    pub fn actions(&self) -> impl Iterator<Item = &'static Action>;       // the shell's and everybody's
    pub fn run(&mut self, action: &Action, tx: &mut Tx);

    // Feature state, one value per type.
    pub fn insert<T: 'static>(&mut self, state: T);
    pub fn get<T: 'static>(&self) -> &T;
    pub fn get_mut<T: 'static>(&mut self) -> &mut T;
    /// Both at once: `T` is taken out while `f` runs, so do not nest it for one `T`.
    pub fn with<T: 'static, R>(&mut self, f: impl FnOnce(&mut T, &mut Shell) -> R) -> R;

    // Vault, objects, navigation.
    pub fn vault(&self) -> Option<&Arc<VaultSession>>;
    pub fn objects(&self) -> &Objects;
    pub fn reload_objects(&mut self);           // after a change of ours, without waiting for the watcher
    pub fn target(&self) -> &Target;
    pub fn open(&mut self, target: Target, how: How, tx: &mut Tx);        // flushes first
    /// The same, and the mode changes with it, once it is open. In Write mode what is typed until then goes into it (3.11).
    pub fn open_in(&mut self, target: Target, how: How, mode: Mode, tx: &mut Tx);
    /// The person asked for a new object: from now on typing is for it, not for the open page (3.11).
    pub fn hold_typing(&mut self, tx: &mut Tx) -> TypingHold;
    /// After a gate, call it again without `then`: the first one is still known.
    pub fn open_vault(&mut self, id: String, then: Option<Target>, tx: &mut Tx);
    pub fn close_vault(&mut self, tx: &mut Tx);   // flushes, then no vault is open: `VaultClosing`, `Opened(Nothing)`
    /// For a link that may name a vault; `None` is the open one.
    pub fn open_linked(&mut self, vault: Option<&str>, target: Target, tx: &mut Tx);
    pub fn open_outside(&mut self, uuid: String);                         // an attachment, in the system's program
    pub fn go_back(&mut self, tx: &mut Tx);   pub fn can_go_back(&self) -> bool;      // and forward
    pub fn mode(&self) -> Mode;                                           // Read or Write
    pub fn set_mode(&mut self, mode: Mode, tx: &mut Tx);
    /// The vault that cannot open before a question is answered. `vaults` draws the question.
    pub fn gate(&self) -> Option<&(Vault, Gate)>;
    pub fn close_gate(&mut self);

    // Background work (section 4.2).
    pub fn spawn<T: Send + 'static>(&mut self, lane: Lane,
        work: impl FnOnce(&Backend) -> T + Send + 'static,
        done: impl FnOnce(&mut Shell, T, &mut Tx) + Send + 'static);
    /// For the open vault. `done` is dropped if another vault is open by then.
    pub fn spawn_vault<T: Send + 'static>(&mut self, lane: Lane,
        work: impl FnOnce(&Backend, &VaultSession) -> T + Send + 'static,
        done: impl FnOnce(&mut Shell, T, &mut Tx) + Send + 'static);
    pub fn link(&self) -> &LinkStatus;          // to the daemon
    pub fn retry_link(&self);

    // Leaving safely.
    /// Run `then` once every plugin and the page are saved. A failure stops it and is shown.
    pub fn after_flush(&mut self, then: impl FnOnce(&mut Shell, &mut Tx) + 'static, tx: &mut Tx);
    /// The same, and `failed` runs when the save failed or the person stayed.
    pub fn after_flush_or(&mut self, then: impl FnOnce(&mut Shell, &mut Tx) + 'static,
        failed: impl FnOnce(&mut Shell, &mut Tx) + 'static, tx: &mut Tx);
    /// Keep saves waiting while a git operation of ours runs (git-38).
    pub fn hold_saves(&mut self, why: &'static str) -> SaveHold;
    /// A feature that writes files of its own looks here first, and again in its `tick`.
    pub fn saves_held(&self) -> bool;
    /// Run a step that writes once, such as making a page: now, or when the last hold ends.
    pub fn after_hold(&mut self, then: impl FnOnce(&mut Shell, &mut Tx) + 'static, tx: &mut Tx);
    pub fn is_saving(&self) -> bool;

    // Talking to the person.
    pub fn confirm(&mut self, ask: Confirm, yes: impl FnOnce(&mut Shell, &mut Tx) + 'static);
    pub fn toast(&mut self, toast: Toast);      // a message, see 3.12
    pub fn fail(&mut self, what: &str, error: impl std::fmt::Display);
    pub fn modal(&mut self, open: bool);        // blocks shortcuts below a feature's dialog
    pub fn blocking_modal(&mut self, open: bool);   // for one that must be answered: no shortcut runs at all
    pub fn dialog_open(&self) -> bool;
    pub fn close_dialogs(&mut self, tx: &mut Tx);   // sends `Event::CloseDialogs`
    pub fn ask_quit(&mut self, tx: &mut Tx);

    // The window.
    pub fn title(&self) -> String;
    pub fn theme(&self) -> Theme;     pub fn is_dark(&self) -> bool;     pub fn zoom(&self) -> f64;
    pub fn width(&self) -> Width;               // Wide, Medium (under 1000 px) or Narrow (under 700 px)
    pub fn panel_shown(&self, side: Side) -> bool;
    pub fn show_panel(&mut self, side: Side, show: bool);
    pub fn tabs(&self) -> Vec<&'static Tab>;    // the ones beside the viewer that is shown
    pub fn tab(&self) -> Option<&'static str>;
    pub fn show_tab(&mut self, tab: Option<&'static str>);

    pub fn emit(&mut self, event: Event, tx: &mut Tx);
    /// Call it after a feature changed files of the open vault itself: sends `Event::VaultWritten`.
    pub fn written(&mut self, tx: &mut Tx);
    pub fn facts(&self) -> &Facts;
    pub fn facts_mut(&mut self) -> &mut Facts;
    pub fn services(&self) -> &Services;
    pub fn services_mut(&mut self) -> &mut Services;
    pub fn settings(&self) -> &UiSettings;      // cerbo_core::ui_settings
    /// Runs twice: now on the copy shown, and on the `Files` lane on what `ui.toml` holds then.
    pub fn change_settings(&mut self, change: impl Fn(&mut UiSettings) + Send + 'static);
    pub fn images(&self) -> &Images;            // one shared rune ImageCache
}

/// What the program was started with; a link comes on top, see 3.9. `wait` finishes loading before the first frame: for `--snap` and tests.
pub struct Start { pub vault: VaultChoice /* Last | Folder(PathBuf) */, pub page: Option<String>, pub wait: bool }
```

Shared widgets are in `widgets`: `dialog`, `footer`, `primary`, `secondary`, `danger`, `Row`, `tree_style` and `message`. Icons are in `icons`; colours the kit has no name for are in `k.ext::<Colors>()`.

`Objects` is the index of the open vault: `entry(uuid)`, `by_title(title) -> Vec<&ObjectEntry>` without case, `icon(uuid)`, `label(uuid)`, `is_temporary(uuid)`. Every feature asks it whether a `cerbo:` link leads somewhere. An unknown uuid triggers one reload before the answer is "gone". No feature resolves a link by title; `by_title` is only a help for tests.

`Target` is `Nothing | Object { uuid, at } | Trash | History | Diff(DiffSource) | Failed(String)`.

#### 3.4 The page text: `Doc`

Autosave, the compare before writing, undo per page (eight pages) and the save state live here. A text that another program wrote ends the undo history of the page (editor-57): an older step would put the old text over that program's work. Only when the person chose that text in the question is it a step to undo (3.10). The caret stays at its text.

```rust
pub struct Doc { /* private */ }
pub enum DocState { Clean, Edited, Saving, ChangedOutside, Failed(String) }

impl Doc {
    pub fn uuid(&self) -> &str;
    pub fn text(&self) -> &str;
    pub fn edit(&self) -> &TextEdit;
    pub fn state(&self) -> &DocState;
    pub fn revision(&self) -> u64;              // grows with every change of the text
}

impl Shell {
    pub fn doc(&self) -> Option<&Doc>;
    pub fn doc_for(&self, target: &Target) -> Option<&Doc>;   // if `target` is the open page
    pub fn doc_edit(&mut self) -> Option<&mut TextEdit>;      // for El::on_edit_opt
    pub fn doc_typed(&mut self, tx: &mut Tx);                 // for El::on_input_change
    /// A change that does not come from the keyboard: a task box, a picker, a table cell.
    pub fn doc_replace(&mut self, range: Range<usize>, with: &str, tx: &mut Tx);
    pub fn doc_keep_mine(&mut self, tx: &mut Tx);
    pub fn doc_take_theirs(&mut self, tx: &mut Tx);
    pub fn doc_retry(&mut self, tx: &mut Tx);                 // after `DocState::Failed`
    /// Gives up a text that cannot be saved, such as that of a deleted page. Undo brings it back.
    pub fn doc_discard(&mut self, tx: &mut Tx);
    /// A feature wrote the open page itself, such as its title: read it now, without waiting for the watcher.
    pub fn doc_look_at_disk(&mut self, tx: &mut Tx);
}
```

#### 3.5 Events, facts, services

Features meet only here. Nobody adds a variant alone.

```rust
pub enum Event {
    // What happened
    VaultOpened, VaultClosing, ObjectsChanged, FilesChanged(Vec<String>), PrefixesChanged,
    Opened(Target), DocChanged, DocSaved(String), ModeChanged(Mode), Focused(bool),
    VaultWritten,                     // a feature wrote a database, a canvas, the tree or a title itself
    Link(LinkStatus), Daemon(cerbo_core::rpc::Event),
    // What somebody asks for; the owner answers
    CloseDialogs,                                                 // everybody
    OpenLink { href: String, from: Option<String> },              // read
    ScrollToHeading(usize), ZoomPicture(Picture),                 // read
    EditTitle,                                                    // write; object_header for other objects
    InsertAtCaret(String),                                        // write
    ShowView(String),                                             // tree
    NewObject { kind: ObjectType, folder: Option<String> },       // tree
    RenameObject(String), DeleteObject(String),                   // tree
    ShowSearch { commands: bool },                                // find
    ShowVaults, ShowVaultInfo(String), ShowAgentSettings,         // vaults
    AddToChat(ChatItem), CommentOn(ChatItem), DraftCommit,        // agent
    ShowCommit { exit: bool }, SyncNow,                           // git
}

pub struct Facts {                        // written by the owner, read by anybody
    pub agent: AgentFacts, pub git: Option<GitFacts>, pub outline: Vec<Heading>, pub heading: Option<usize>,
    pub tree_order: Vec<String>, pub attachments: usize, pub trash: usize, pub temporary: Vec<Temporary>,
    pub selection: Option<ChatItem>, pub commit_draft: Option<Result<String, String>>,
}

pub struct Services {                     // each has a working default until its owner sets it
    pub markdown: fn(&Shell, &MarkdownSpec, &mut Cx<Shell>) -> El,                // read
    pub diff: fn(&Shell, &DiffSpec, &mut Cx<Shell>) -> El,                        // read
    pub sign_in: fn(&mut Shell, SignInAsk, SignInDone, &mut Tx),                  // git; SignInDone is called once with the answer
    pub agent_setup: fn(&Shell, &mut Cx<Shell>) -> El,                            // vaults
    pub quit_checks: Vec<QuitCheck>,      // tree, git: { applies: fn(&Shell) -> bool, view: fn(&Shell, &mut Cx<Shell>) -> El }
    /// git: the person chose Quit and everything is saved. Commits, then ends with `tx.close_window()`.
    pub quit: fn(&mut Shell, &mut Tx),
}
```

`VaultWritten` closes a gap: the watcher reports our own writes a moment later, and until then `git` would take its last status as current. It marks the status as out of date on this event, so quitting right after an edit still commits it.

The defaults keep features testable alone: Markdown is drawn by the kit's plain `Markdown`, a diff as two texts, a sign-in question is answered "cancelled". A test in one crate asserts that the event was sent; the whole-app tests check the answer.

#### 3.6 Leaving

`Flush` is `Clean | Saving | Failed(String)`. Opening another object or vault, git operations, closing and quitting all go through `after_flush`. It asks every plugin again on each poll until all are clean, for at most 5 s, and then runs the closure. The close hook answers `CloseResponse::Defer` and closes the window later with `Tx::close_window`.

- **Every write into the vault respects `saves_held()`**, not only the page: a database, a canvas, the tree, a title, a restore from the trash. The feature keeps the change and writes it in its `tick` once the hold ends, and its `flush` says `Saving` until then.
- **A feature whose writes can be on their way has a `flush`.** It answers `Saving` while one runs and `Failed(why)` once when one was refused. A change that is neither written nor told is a bug.
- Nothing is marked as busy before `after_flush` has run its closure. A dialog that must show that it waits, or go back when saving fails, uses `after_flush_or`.
- What is typed while the next page or vault is being read is saved too, before that page or vault takes the place of the old one.
- A `SaveHold` older than 5 s no longer keeps the person: the save runs beside git. The compare before each write protects a page that git changed meanwhile.
- If something cannot be saved, opening another page or vault stops and the reason is shown. Closing asks "Quit without saving?" instead, so the window can always be closed. A `flush` only returns `Failed(why)`; the shell shows it. For the open page that is the short message "This page is not saved", because the bar above the page has the reason and the ways out for as long as it lasts (3.10).
- A file that was pasted or dropped and is still being stored counts as not saved. A download from the web does not: its link goes into the page later, also after that page was left. Only quitting ends it, and the quit question says so.
- Once the app is leaving, nothing new begins: a vault that is still loading does not open any more, and steps that waited for the same saves do not run.
- Quit in the quit dialog saves and then calls `Services::quit`, which commits. The close button of the window asks first while a `QuitCheck` applies, such as that of `git` while there is something to commit. If nothing asks but something still has to be saved, it goes the same way as Quit, because what is saved then is new to git.
- If the session ends without asking, `on_quit` waits up to 5 s for the last saves, also during a hold and after a failed one. Nobody can be asked then: the text of a page that also changed elsewhere is lost, and the version on disk stays.

#### 3.7 A handler in a feature

```rust
TextInput::new(&s.get::<Find>().query)
    .on_edit(|s: &mut Shell| &mut s.get_mut::<Find>().query)
    .on_change(|s: &mut Shell, tx| search(s, tx))
    .build(&cx.kit())
```

A handler always names `Shell`. If a feature uses `.on_edit(|f: &mut Find| ..)`, it compiles and panics on the first click, so every interactive element needs a test that touches it.

#### 3.8 Layouts

The shell decides by the width of the window, in points after the interface zoom (`layout.rs`, `frame.rs`):

| `Width` | From | Tree | Right panel |
|---|---|---|---|
| `Wide` | 1000 | beside the page | beside the page |
| `Medium` | 700 | beside the page | floats over the page, from the right |
| `Narrow` | 360, the smallest window | floats, from the left | floats, from below, 60 % of the height |

- Only one panel floats at a time. Escape, a click beside it, or another width closes it. Whether a floating panel is open is not stored; whether a docked one is, goes to `ui.toml`.
- Docked panels leave the page at least 360 points while they can shrink: the right one gives way first (down to 250), then the tree (down to 200). The wanted widths stay, so a wider window brings them back. The width of the tree is stored, that of the right panel is 280 at every start.
- In a narrow window the toolbar gives buttons away: the vault and New stand at the top of the floating tree, Forward and the button of the right panel are in the menu. Opening an object closes the tree.
- The viewer that is shown decides which tabs the right panel has; without any there is no panel. The remembered tab wins where it exists, then Agent, then the first one.

A feature draws into the room it gets and asks `s.width()` only where it must differ. `find` holds the tests of the layouts, although the shell draws them.

#### 3.9 A link given at start

`cerbruno/src/args.rs` reads the command line: `--vault`, `--page`, a link, `--version` and `--help`. Anything else is an error with the usage and exit code 2, and no window opens. The flags of Rune, such as `--snap`, work only in a debug build or with the feature `e2e`.

`cerbruno <link>` opens the object of a `cerbo:` link. `main.rs` takes the argument that starts with `cerbo:` and hands it to `cerbruno_find::open_at_start` right after `Shell::new`. That waits on the `Files` lane until the first vault is read, because a link without a vault means that one, and then calls `Shell::open_linked`. The link wins over `--vault` and `--page`. A link that names no object, or a vault that is not registered, shows an error, and the app stays open.

Each start has its own window, and `cerbruno` does not register itself for `cerbo:` links (section 9, shell-82).

#### 3.10 Decisions after using the app

On 2026-12-31 the built app was used on a virtual display, as a person would use it. These choices came out of that and of the reviews. Each is a requirement of the spec.

**The question about an outside change never takes typing** (`crates/read/src/changes.rs`). The old dialog takes the keyboard at once: in a sentence that goes on, a `p` opened the comparison and the next Enter loaded the other version, so the person's text was gone. Now:

- For one second after it appears, and after every key in that time, no key answers the question. Escape and the mouse work at once.
- If the person typed in the last two seconds before, those keys go on into the draft, Enter as a line break. It is two seconds because the save that finds the change comes after a pause of its own.
- The button marked first changes neither version: "Preview diff" in the question, "Decide later" in the comparison.
- "Load changes" is one step to undo, so the draft comes back with Ctrl+Z. An outside change that came without a question still ends the undo history (3.4).
- While the question is open, the bar in the page is hidden, because it asks the same. It shows once the question is closed without an answer.
- While an input method, such as one for Chinese, is in the middle of a word, the question waits: it comes one second after the last step of the word. Otherwise it would take the focus away and the word would be lost.

**Delete and Backspace are about what is selected** (`crates/data`). `page.delete` has the same keys for the whole object, so a selected cell or card led to "Delete database?" or "Delete canvas?". Now a selected cell is emptied, and selected cards and edges are removed while the canvas is edited. Only with nothing selected in it do the keys mean the object, and then a question comes first. In a cell editor and during a drag they never reach the command. The plugin takes the keys in its `on_key` too, because a click beside everything or an answered question leaves nothing with the focus.

**Undo stops at a pause** (`crates/write/src/lib.rs`). Rune joins everything typed since the last move of the caret into one step, however long the person paused. After half a second without a change, `write` ends the step with `TextEdit::break_history_group`, as the old editor did.

**An API key belongs to one server** (`crates/vaults/src/agilo.rs`). The old app keeps the stored key when the address changes and the key field is empty, and would then send it to the new server. Now a stored key counts only for the address it was stored for; all addresses of OpenRouter are one. Saving another address without a key stores nothing and says for which server the stored key is. To use a server that needs no key, the person removes the stored one first.

**A page that cannot be saved offers the ways out** (`crates/write/src/notice.rs`). A bar above the page says why, for as long as it lasts: "Try again" and "Discard changes" after a failed save, "Load the other version" and "Keep mine" after an outside change, and for a deleted page "Restore with my text", "Copy my text" and "Discard changes". When the person tries to leave, the bar adds that the page stays open until one of these is chosen. Long reasons take at most four lines, so the buttons stay on the screen. Discarded text comes back with Ctrl+Z. The bar of reading mode (`crates/read/src/preview.rs`) is simpler: for a deleted page it shows the plain error, "Try again" and "Discard changes".

**A canvas keeps what could not be saved** (`crates/data/src/canvas`). The old app shows the saved canvas again after a failed save, and the person's work is gone. Now:

- After an error the board stays as it is, with the reason and two buttons, "Try again" and "Discard". Only Discard goes back to the saved canvas.
- If the file is newer than the board, the person's changes are made again on the newer canvas and saved (`board::rebased`). Where both sides changed the text of one card, the person's stays and a message quotes the other. A card that was deleted elsewhere comes back if the person changed its text; any other change to it has no place, and a message names it. Whoever is leaving is stopped once to read that.
- Text in an open dialog of the canvas goes onto the board when something else closes the dialog.

**A table is not written if that would cut cells off** (`crates/data/src/database`). `core` drops the cells of a row that go beyond the header. `cerbruno` refuses every edit that would write such a table, says which row it is, and leaves the file as it is. The CLI, the MCP tools and the old app still cut them off; the right place for the check is `core`, which this change does not touch.

**Escape leaves the tree** (`crates/tree/src/rows.rs`). Tab walks through the rows, as in the old app, so the keyboard could not get out. Escape first closes the menu of a row and then moves the focus to the main area; in the drawer of a narrow window it closes the drawer. A tree without rows takes no keys, and Tab goes on.

**A damaged vault does not look empty** (`crates/backend/src/session.rs`, `crates/tree/src/rows.rs`). With a `cerbo.toml` that cannot be read the vault is refused with the reason (4.3); a vault that is already open stays. When only the order of the tree cannot be read, the sidebar says "Could not read the tree", why, and offers "Try again". "No pages yet." appears only after the tree was read.

A smaller one: when the open object disappears from the vault, a message says so, where the app went on with another page without a word before. Whoever deletes it in the window itself gets no message.

#### 3.11 Typing ahead

Making a page takes a moment, on a slow disk a long one. What the person types after Ctrl+N or "Create page" is meant for the new page; before, it went into the page that was still open. The shell keeps these keys (`crates/shell/src/ahead.rs`):

1. The feature calls `hold_typing` before the job that makes the object and keeps the `TypingHold` in the answer of the job. From then on the page field gives up the focus, and keys that belong to no action are kept in order. Text of an input method is kept too.
2. In the answer it calls `open_in(target, how, Mode::Write, tx)`. The mode changes when the object is open, not before, so the old page does not switch on its way out.
3. As soon as the field of the new object can take the focus, the kept keys are sent to it, and what is typed meanwhile follows them. In a new page the caret starts below the heading. An object with a title of its own gets them in the title.

Rules:

- If the person goes on in another field meanwhile, such as the chat, that field keeps its keys, and the new page does not take the focus from it.
- If nothing opens that could take the keys, because the page could not be made or another one was opened instead, a message "What you typed is in no page" shows the text.
- Escape and keys pressed while a dialog is open are not kept.
- A page that opens with `Mode::Read` takes no keys.

A feature that makes an object to write in uses these two calls; `tree` and `find` do.

#### 3.12 Messages

`toast` and `fail` show a message over everything else, also over dialogs (`crates/shell/src/talk.rs`, `dialogs.rs`). A message covers what lies under it, so:

| Where | When |
|---|---|
| bottom right, above the round button of a page | no dialog is open |
| bottom left, away from the buttons of the dialog | a dialog is open |
| top right, below the toolbar | a dialog is open in a narrow window |

- An `Info` goes away after 6 seconds. A `Warning` and an `Error` stay until they are closed.
- A message takes the presses on its whole area. They reach nothing under it, and they do not count as a click beside the dialog, so the dialog stays open.
- The same message is shown once: told again, it moves to the end. One with a button may stand there twice, because it may be about something else.
- Closing a message gives the focus back to where it was. A click on its text does not take it.
- Long words such as paths are broken. The reason takes at most eight lines and is shown whole as help.

The cards of a sync belong to `git` and stand in the same corner. They take the pointer in the same way; good news goes away after 8 seconds, the rest stays. While a dialog is open a failed sync is told as a message too, because the card is behind the dialog. Placement was tested with the shell's own questions only: a tall dialog in a narrow window can still be covered at its top.

### 4. Backend

`cerbruno-backend` knows nothing about Rune. It uses `cerbo-core` with the features `embeddings` and `ssh`.

#### 4.1 Where the logic of `src-tauri` goes

| Now in `src-tauri/src` | Goes to | Notes |
|---|---|---|
| `lib.rs` start steps, `vault_open`; `storage.rs`, `window.rs` | `backend::session`, `backend::start` | open steps in the order of `lib.rs:487-542` |
| `page.rs`, `object.rs`, `view.rs`, `database.rs`, `canvas.rs`, `ontology.rs`, `search_history.rs`, `info.rs` | calls to `core` inside each feature's jobs | thin wrappers; nothing to move |
| `temporary.rs` `ctx_for` | `VaultSession::ctx_for` | |
| `index.rs` page and object watchers | `backend::watch` | without the index worker |
| `semantic.rs` | `backend::index` | |
| `agent.rs` `DaemonLink` | `backend::daemon` | the Tauri part becomes a sink closure |
| `agent.rs` files, clipboard, OpenRouter check | `crates/agent`, `crates/vaults` | |
| `git*.rs`, `clone_progress.rs`, `remote_notification.rs` | `crates/git`, `crates/vaults` | the clone goes to `vaults` |
| `vault.rs` | `crates/vaults` | |
| `link_handler.rs` | not ported | section 9; a link given at start is 3.9 |

Code is copied, not moved, because the old app keeps running. When the old app is removed, its copy goes with it.

#### 4.2 Threads

```rust
pub enum Lane {
    Files,    // one thread: every read and write of the vault, in order
    Index,    // one thread: SPARQL, links, search, embeddings
    Daemon,   // up to 4 threads: short calls on pooled connections
    Free,     // a thread per job: clone, import, sizes, HTTP, long daemon calls
}
```

A job that panics is reported and does not stop its lane, but its `done` never runs. So a job that somebody waits for, such as a save, wraps its work in `cerbruno_backend::no_panic`, which turns the panic into an `Err`. A finished job sends its `done` closure through one channel and calls the `Waker` that Rune gives in `AppSpec::setup`. `poll` drains the channel on the UI thread. This works headless too; `AppHandle` would tie features to a window. Nothing on the UI thread may read a file or wait for a lock.

The `Files` lane wraps each job in `cerbo_core::guide::collecting_warnings` and shows the warnings as one toast (vault-20).

The process ends without the destructors of RocksDB (`skip_destructors`): a job may still be inside it when the window closes, and ending normally then crashed.

#### 4.3 Vault session

```rust
pub struct VaultSession { pub id: String, pub name: String, pub root: PathBuf, /* private */ }

/// What must be asked before a vault opens. A folder that is no vault and a damaged `cerbo.toml` are `Refused`.
pub enum Gate { Ready, RenameFolder(..), Migrate(..), NotFetched(..), Refused(String) }

impl Backend {
    pub fn start(dirs: CerboContext) -> Backend;              // the first job prepares the folders
    pub fn set_waker(&self, waker: Waker);
    pub fn next_notice(&self) -> Option<Notice>;              // ObjectsChanged, FilesChanged, Link, Daemon, Warnings, JobFailed
    pub fn run(&self, lane: Lane, work: impl FnOnce(&Backend) + Send + 'static);
    pub fn vaults(&self) -> Result<Vec<Vault>, String>;
    pub fn vault_at(&self, folder: &Path) -> Result<Vault, String>;
    pub fn last_vault(&self) -> Result<Vault, String>;        // with remember_vault, last_page, remember_page
    pub fn gate(&self, vault: &Vault) -> Gate;
    pub fn open(&self, vault: &Vault) -> Result<VaultSession, String>;
    pub fn daemon(&self) -> &DaemonLink;
    pub fn finish_files(&self, limit: Duration) -> bool;
    pub fn quit(&self) -> Result<(), String>;                 // last: clears the temporary objects
}
impl VaultSession {
    pub fn ctx(&self) -> CerboContext;
    pub fn ctx_for(&self, uuid: &str) -> CerboContext;        // the temporary store when it holds the object
    pub fn index_ctx(&self) -> VaultContext;
    pub fn objects(&self) -> Result<ObjectList, String>;      // the vault's and the temporary ones
    pub fn read(&self, uuid: &str) -> Result<String, String>;
    pub fn attachment_file(&self, uuid: &str) -> Result<PathBuf, String>;
    pub fn save(&self, uuid: &str, text: &str, base: &str) -> Result<Saved, String>;   // Yes | ChangedElsewhere
    pub fn overwrite(&self, uuid: &str, text: &str) -> Result<Saved, String>;
}
```

#### 4.4 Outside changes

One `notify` watcher per vault, ported from `index.rs:217-471`: 200 ms of quiet, then `FilesChanged(uuids)` when the contents of objects changed (page texts, tables, canvases, attached files; also by our own saves) and `ObjectsChanged` when a title, type, path or the set of objects changed. It is our own rather than the daemon's `PageChanged`, so a page is still protected when the daemon is not running.

#### 4.5 Index

`backend::index` calls the one-shot functions of `cerbo_core::semantic` (`query`, `backlinks`, `similar`, `hybrid::search`, `refresh_embeddings`). Each opens the index, catches up with the files, answers and releases the lock. The old index worker is therefore not needed. Rules:

- call `set_sync_watched(true)` at start, or a save waits up to 5 s for a busy index;
- similar notes and hybrid search use `refresh_embeddings: false`; changed pages are embedded every 10 minutes, only in a vault that has embeddings;
- a newer search replaces a waiting one;
- a feature asks through `index::Latest`: `let question = latest.ask()`, and drops the answer unless `question.is_latest()`;
- `IndexError::Busy` is shown as "temporarily unavailable", and the feature asks again after `index::ASK_AGAIN` (2 s). The backend does not repeat it by itself.

`Call::Similar`, `SearchHybrid` and `Sparql` of the daemon were considered. The daemon has no call to switch embeddings on, so the model code would be needed here anyway, and search would stop with the daemon.

#### 4.6 Daemon

```rust
impl DaemonLink {
    pub fn start(&self);                          // the program and the test driver call it
    pub fn status(&self) -> LinkStatus;           // Connecting, Connected { version, note }, Unavailable(String)
    pub fn retry(&self);
    pub fn call(&self, call: Call) -> Result<Value, RpcError>;
    /// Its own connection and time limit: sync, fetch, commit, drafts.
    pub fn call_slow(&self, call: Call, limit: Duration) -> Result<Value, RpcError>;
    pub fn connect(&self, limit: Duration) -> Result<Client, RpcError>;   // for a stream of one's own
    pub fn show_remote_changes(&self);
}
```

- The link starts with the app on its own thread and never delays the first frame. `rpc::launch::connect_or_replace` finds or starts `cerboid` and replaces one of an older protocol.
- An event thread subscribes, forwards everything as `Event::Daemon`, pings when quiet, and reconnects after 0.5 s, doubling to 10 s. After `Resync` each owner loads its state again.
- Closing the window leaves the daemon running.

Problems solved without touching `core`:

| Problem | Solution |
|---|---|
| `vault_set_active` and `vault_update_last_page` refuse auto-registered vaults (`core/src/vault.rs:410`, `:422`) | write the same fields with the public `core::state::update` |
| Saves bypass the daemon's write queue (git-38) | `after_flush`, then `hold_saves` until our git call has answered. The compare before each write stays |
| `temporary::clear` deletes the store of every vault, also what the old app shows | clear only if no other app holds the app lock, at start and at quit. `AppLock::try_exclusive` cannot tell, because `cerboid` holds the lock too and outlives the apps; `/proc/locks` names the holders (Linux only: elsewhere nothing is cleared) |

The reverse still holds: the old app clears our temporary objects when it starts.

#### 4.7 Errors

Jobs return `Result<T, String>` or a small enum when the UI reacts differently to each case. An expected problem is drawn where it happened. Everything else goes to `s.fail("Could not rename the page", e)`, a toast that stays until closed. Nothing is only logged if the person's action did not happen.

### 5. Editor

The page stays one raw Markdown `text_input`. The text is never transformed; everything is decoration over it.

#### 5.1 What goes where

| Need | How |
|---|---|
| Hidden syntax, per element (editor-02) | `conceal`. `[[Title]]` and `![[file]]` are ordinary text here; an inline element shows its marks while the selection touches it, a block while the caret is in it |
| Task box (05) | `replace_ranges` draws a glyph for `[ ]`; `on_input_press` compares `p.offset()` and calls `doc_replace` |
| Link (07, 25) | brackets and address concealed; Ctrl+click in `on_input_press` sends `Event::OpenLink`. Broken when the vault has no such object |
| Picture on its own line (08) | the source line concealed, the picture in a line widget below it |
| Picture inside a sentence | the text styled as a link, the picture below the line. Rune has no inline element in an editable field |
| Table (09) | as a picture, drawn from the parsed cells. A click puts the caret into the source, which shows the lines again |
| Code colours (06) | spans, made outside the keystroke for blocks near the view |
| Pickers for `[`, `](cerbo://`, `:`, `[Label]{`; not for `[[` | `PopupList` at `Cx::caret("write-field")`; keys through `on_input_key` while it is open |
| Drop and paste of files | `on_drop_files` with `Tx::text_offset_at`; `on_input_paste` |
| Position per page | caret and scroll per vault and uuid, in the `cursor.toml` of Cerbo's own config folder that the old app also uses, never in the vault; restored after the first layout |

A table hides several whole lines. This works: conceal from the line break *before* the block to its end, and put the line widget on the line before it. Then no empty line stays. A block at the very start of a page has no line before it; no test covers that case. Up and Down jump over a concealed block; `on_input_key` has to put the caret into it (`parity/rune.md`, "Tried").

#### 5.2 Speed

Goal: a median under 8 ms per key at 200 KB, measured by `examples/typing.rs` in a release build; the spec's own limit is 16 ms at the 95th percentile for 137 KB. The prototype took 10 to 11 ms at 200 KB, of which 4 ms was parsing. Measured on 2026-12-31 with what is built now, median per key:

| Page | Median |
|---|---|
| 5 KB | 0.4 ms |
| 50 KB | 1.2 ms |
| 200 KB | 5.2 ms |
| 137 KB with a table in each section | 8.2 ms |
| with 137 tables and 137 pictures | 2.2 ms |

So the goal is met. `tests/speed.rs` checks the limit of the spec: in a release build with `CERBRUNO_BUDGETS=1` all of its tests passed three times in a row, with about 10 ms at the 95th percentile for 137 KB.

Three facts from Rune's source shape it:

1. Rune has a fast path that lays out only the edited paragraph, but the hint it needs is set only for a field without concealed or replaced text (`rune-el/src/el/text_spec.rs:349`). Live preview always conceals, so our field never gets that hint.
2. A single line widget also switches the fast path off for the whole text (`rune-text/src/paragraphs/layout.rs`, `no_pills_or_blocks`). Paragraphs are still cached, but all are looked up again.
3. A line widget of height `Auto` starts at 0 in each frame. The field is then laid out twice, and every paragraph between the first and the last widget is shaped again: a key took 39 ms at the 95th percentile on a page of 137 KB with a table in each section. So `Drawn` reads the height that was laid out last and gives it as `Fixed`; `Auto` is only for the first time.

What is built:

- **Parsing by block.** `Preview` is a list of top-level blocks, each with its own text range and decorations relative to its start. An edit parses the touched block and its neighbours; if the next untouched one still starts at the same place, everything after it only moves. An edit near a link definition falls back to a full parse. A test compares the result with a full parse over random edits.
- **Painting by block.** `Sheet` keeps what was painted under the id of the block, until the block, the theme, the objects or the prefixes change.
- **Slow work outside the keystroke.** Outline, title, link state and code colours run after 150 ms of quiet or on a lane.

What still grows with the page: comparing and copying the text, shifting and joining the ranges, because Rune wants absolute ones, and Rune's own layout.

`examples/typing.rs` also measures a page with 137 tables and 137 pictures, because of fact 2. `tests/speed.rs` holds the budgets for typing, opening and leaving; it always prints the times and fails on them only with `CERBRUNO_BUDGETS=1`, which is meant for a release build on the reference machine.

If the goal is missed, profile first: Rune can log frames by stage (`frame-profile` with `RUNE_FRAME_LOG`). If only the page with tables is over the limit, the last resort is to split the field at tables and pictures. Selection, undo and arrow keys across the pieces would then be our job, so this needs a decision, not a quiet change.

#### 5.3 Reading mode

The `read` crate draws with the kit's `Markdown`, using its hooks for links, task boxes, code and mermaid. Before drawing, the text passes a small step for Cerbo's own syntax: mentions, `cerbo:` links and `cerbo:` pictures. `[[Title]]` and `![[file]]` are plain text (user, 2026-12-31): no link, no picture, no new page. A `cerbo:` link to an object the vault does not have is drawn as broken, which the old app did only in Write mode. The same function serves agent messages and canvas cards through `Services::markdown`. Raw HTML in a page is shown as text: Rune has no HTML engine. PDF files open in the system's viewer.

### 6. Tests

#### 6.1 Layers

| Layer | Where | Proves |
|---|---|---|
| Unit | in each crate | parsing, tree moves, cell checks |
| Feature e2e | `crates/<package>/tests/` | the ids of the package: real `Shell`, real vault, real `cerboid`, real git; no other feature |
| Whole app | `cerbruno/tests/app_*.rs` | what crosses features: comment to agent, sync during an edit, quit with everything unsaved |
| Smoke | `cerbruno/tests/smoke.rs` | the real program on a virtual display |

The first three drive Rune's `Runtime` without a display. They click, type and read the element tree, as a person would, and check the files on disk. A test must not set state directly to reach its assertion.

#### 6.2 Testkit

```rust
let home = TestHome::new();                      // own config, cache, data, run and home folders
let vault = home.vault("notes");
let id = vault.page("Plans", "one");             // also .library(), .hardware(), .board(), .attachments(),
                                                 // .ontologies(), .mixed(), .large_page(), .git_init()
home.daemon();                                   // a real cerboid with its own socket, running
home.install_daemon();                           // or only installed: the app starts it
home.agent(json!({ /* script */ }));             // cerbo-fake-agent, as the old e2e suite uses it
let remote = home.git_remote(&vault);            // a bare repository; also with_password() and over_ssh()
let desktop = home.desktop();                    // takes the notifications

let mut ui = Ui::open_page(&home, &vault, &id, &[&cerbruno_tree::PLUGIN]);
ui.click("treeitem", "Plans");
ui.right_click("treeitem", "Plans");
ui.keys("ctrl+shift+p");
ui.type_text("write-field", "137 apples");
ui.until("the page is saved", |_| vault.read(&id).contains("137 apples"));
ui.look("write-field").fill;                     // colours, size and focus of one element
ui.until_said("Could not save the page");        // words anywhere in the window
ui.outside();                                    // opened addresses and paths
```

- **One process per test.** Folders are chosen by environment variables, which are shared by a whole process. The foundation adds `cargo-nextest`, which starts every test in its own process and in parallel. `TestHome::new` fails on a second call in one process and says to use nextest.
- **Old fixtures are ported** from `e2e/session.ts`, `e2e/fixtures/`, `vault-git-helpers.ts` and `ssh-server.ts`.
- **Two clocks.** `rt.frame(dt)` moves the window's clock, so autosave needs no waiting. `until` waits in real time for threads and the daemon, for at most 20 s.
- **Programs under test.** `cerboid` and `cerbo-fake-agent` come from the main workspace. They are built once into `target/daemon` (the command is in `cerbruno/README.md`), and `CERBOID_BIN`, `CERBO_E2E_FAKE_AGENT` and `CERBO_E2E_AGILO` name others. A test stops with that command in its message if one is missing; it never skips silently. They are not built again by themselves after a change in the main workspace.
- **The mock embedder** needs `cerbo-core/test-utils`, a dev-dependency feature that is never in a release build.
- **Always on:** `verify_memos(STRICT)`, `strict_keys(true)`, and a check that no key that starts with the name of a plugin, or with `action-`, is used twice. Widgets of the kit repeat their inner keys.
- **The link to the daemon** is started if the home has one, as in the real program. `Ui::start_link()` starts it without one.
- **The daemon belongs to the test** and is stopped by its process id at the end.

#### 6.3 From a test to an id

```rust
#[test]
fn a_row_can_be_dropped_into_a_folder() {
    covers!("tree-15", "tree-16");
    ...
}
```

`parity.toml` lists all 459 UI ids: `id`, `title`, `package`, and `left_out = "reason"` where it applies. The foundation made it from the parity files; the 30 later ids were added by hand to both.

`covers!` returns a guard. An unknown id fails the test at once. When the test ends, the guard writes `id, test name, passed or failed` to `$CERBRUNO_COVERAGE_DIR`. Then:

```bash
cargo run -p cerbruno-testkit --bin parity       # table per package, ids without a test, percentage
```

An id counts when at least one test names it and none of its tests failed. The program ends with an error below 414 ids (459 minus 45). An id that is left out needs `left_out` in `parity.toml`, or it is listed as one without a test. Ids that mean the same (section 8.3) are named together in one test. The number proves that a test exists, not that it is good: the integrator reads the test beside the parity entry. The scenarios of the spec are a second list: `coverage.md` names the test for each and says which have none.

#### 6.4 Smoke suite

`cerbruno/tests/smoke.rs` starts the program with `--inspect-socket` under `xvfb-run -d`, as `e2e/run.sh` does, and drives it with Rune's JSON-RPC. A debug build always has the socket; a release build would need the feature `e2e = ["rune/tooling"]` (not tried). Without a graphics card it draws with software Vulkan: the test sets `VK_DRIVER_FILES` to `CERBRUNO_SOFTWARE_VULKAN`, which the dev shell provides. Each takes 3 to 8 seconds.

1. start, open a page, type, close; the file has the text;
2. start without a daemon; the app starts one, and it is still there after closing;
3. start with a `cerbo:` link: its object opens in its own vault, not in the last one;
4. change the open page from outside; the question appears;
5. two windows of the app on one vault;
6. `--snap` in light and dark: the pictures are not empty;
7. the window has no frame, a smallest size of 360×480 and the id `cerbruno`, as `xprop` reads them from the X server.

There is no window manager on that display, so moving, resizing and maximizing the window are still to be checked by hand.

### 7. Foundation, before the parallel part

Done. It stays here because the tasks refer to it.

Three people can do it at once, one crate each, after step 1.

1. **Workspace** (one person first): twelve crates that compile, today's code moved (`vault.rs` and `worker.rs` to `backend`, `app.rs` to `shell`, `preview.rs` to `write`), `resolver = "3"`, all dependencies and `Cargo.lock`. Rune features: `rune/native-file-dialog`; `rune-kit/markdown`, `mermaid`, `math`. Others: `notify 8`, `notify-rust 4`, `ureq 3`, `serde_json`, `uuid`, `chrono`, `similar`.
2. **`backend`**: lanes, session with gate and open steps, watcher, index, daemon link, start and quit steps.
3. **`shell`, contract**: everything in section 3 with working defaults; the action registry and key router; `Doc`.
4. **`shell`, frame**: toolbar, window without a system frame, docked and overlay panels with stored widths, right tab strip, navigation history, last page, toasts, the confirmation dialog.
5. **`shell`, look**: `KitTheme` with the colours of `shell.md` in light and dark, the icon set, 32 px controls, focus ring, interface zoom. Small shared widgets: dialog frame, menu row, object row, empty state.
6. **`testkit`**: section 6.2, `covers!`, `parity.toml`, the `parity` program, fixtures.
7. **Try before relying on it**, each with a small test that stays. Done: `crates/shell/tests/tried.rs`, `crates/testkit/tests/ui.rs` and `tests/smoke.rs`; the answers are in `parity/rune.md` under "Tried". It was about:
   - several concealed lines with a line widget, and the caret entering and leaving them;
   - resizing a card in `NodeGraph`, which reports no size change; the alternative is our own handles over the node;
   - joining edges to a card's side through ports;
   - a lens such as `|s: &mut Shell| &mut s.get_mut::<T>().edit` in `on_edit` and `NodeGraph::new`;
   - one file dialog, one notification, one smoke test under Xvfb;
   - nextest with the `run.sh` runner.
8. **`devenv.nix`**: `cargo-nextest`, `xprop` and software Vulkan. It is the only file outside `cerbruno/` and this change that is edited.
9. **Freeze**: the foundation's own ids pass, all crates build, the integrator says "go".

The help and the command mode that shell-01 and shell-29 describe belong to `find`, so those two ids moved there.

The foundation covers 51 ids, without the later ones (8.1): tree 06-07 · shell 02-06, 14-15, 17, 32-33, 35-36, 43, 56, 73-76, 88, 90, 92-93, 110-113, 121, 133-136, 139-147 · viewers 01, 03 · vault 18-19, 103 · agent 02, 05-07.

### 8. Work packages

#### 8.1 Overview

"Old lines" counts the Svelte and TypeScript to replace, without tests. It is the only size measure at hand; the number of ids says little, since one id can be a colour or a whole canvas.

| Package, crate | Ids | Old lines | What makes it hard |
|---|---|---|---|
| P1 `tree` | 61 | 4,600 | drag and drop inside views |
| P2 `write` | 42 | 4,600 | speed, decorations |
| P3 `read` | 47 | 4,000 | Cerbo's Markdown on the kit's renderer |
| P4 `find` | 59 | 5,700, part of it in the foundation | three window widths |
| P5 `vaults` | 61 | 4,800 | about 12 dialogs, clone and migration |
| P6 `data` | 28 | 5,900 | grid cell editors, canvas |
| P7 `agent` | 43 | 6,700 | streaming feed, session states |
| P8 `git` | 27 | 5,400 | conflicts, sign-in |

The numbers and the lists of 8.2 are those of the plan. The 30 ids added on 2026-12-31 (tree-109 to 113, editor-84 and 85, shell-178 to 186, viewers-96 to 99, vault-104, agent-153 to 161) are not in them; `parity.toml` names the package of each.

P7 is the largest, so its settings and Agilo's set-up went to P5. P2 has fewer lines but the most open questions.

#### 8.2 Contents

**P1 `tree`: sidebar, views, trash, temporary objects, creating objects.**
tree 01-05, 08-31, 34-54 · shell 09, 23-25, 28, 114 · editor 46, 60, 83 · viewers 05 · agent 90.
Handles `NewObject`, `RenameObject`, `DeleteObject`. Writes `tree_order`, `trash`, `temporary`. `TreeModel` has no remove or move, so rebuild it and keep the open folders. Query nodes run on the `Index` lane. Temporary objects need the daemon.

**P2 `write`: Write mode.**
editor 01-24, 47-51, 68-75 · tree 32, 55 · shell 16, 41, 46.
Section 5. Also the format toolbar, and the emoji and mention pickers that no spec names. Handles `EditTitle` and `InsertAtCaret`; writes `selection`. Starts with speed, before adding decorations.

**P3 `read`: reading mode, links, pictures, changes.**
editor 25-31, 35-45, 52-54, 57-59, 61-67, 81 · tree 56-58 · shell 26-27, 106-109 · viewers 02, 74-76 · git 11, 33.
Markdown and diff services, link following, picture viewer, fullscreen zoom, the question about outside changes, the Attachments and Outline tabs. Delivers `Services::markdown` first, since P6 and P7 use it.

**P4 `find`: search, commands, links, console, window layout.**
shell 01, 07-08, 18-22, 29, 31, 39-40, 42, 47-55, 57-70, 81, 89, 91, 94-97, 102-105, 115-120, 122-125, 137-138.
Search and command mode, history, the Links tab with similar notes, SPARQL, help, About, the quit dialog, theme button, page menu, overflow menu, medium and narrow layouts. The layout ids live in the shell's frame: P4 tests them there and asks the integrator for changes.

**P5 `vaults`: vaults, clone, import, agent settings.**
vault 01-17, 21-25, 94-102 · editor 79 · shell 10-13, 44-45 · git 20-28 · viewers 65 · agent 41, 64-67, 77, 80-86.
Selector, new, clone, Vault info with git set-up, rename, remove, migration, fetch, import; permissions, host paths, MCP switches, Agilo. Uses `Services::sign_in`; its own tests answer it with a stub.

**P6 `data`: databases and canvases.**
viewers 06-21, 36-45 · tree 59-60.
Grid with cell editors per type, column dialog, tables, units; canvas with cards, edges, groups, zoom. Both save through `core` on the `Files` lane and take part in `flush`.

**P7 `agent`: the Agent tab.**
agent 01, 03-04, 08-15, 18-26, 28-31, 35-40, 54-59, 61-63, 87 · viewers 77-78 · editor 80.
Header, composer, attachments, context, feed, tool groups, approvals, sessions, model choice, usage, the comment dialog. Handles `AddToChat`, `CommentOn`, `DraftCommit`. The reducer from session events to feed rows is pure code with unit tests, ported from `feed.ts`.

**P8 `git`: commit, sync, history; ontology viewer.**
git 01-10, 12-19, 29-32 · viewers 57-61.
Indicator, Commit & sync, notices and notifications, conflicts, History tab, vault history, exit commit, sign-in dialogs. The ontology viewer is unrelated; it is here to balance the work, as its own module. Delivers `Services::sign_in` first.

Every package depends only on the freeze. Nobody waits for another package: until a service is there, its default answers.

#### 8.3 One behaviour, several ids

| Built by | Same behaviour |
|---|---|
| P1 | shell-24, shell-25 = editor-46, editor-83 |
| P2 | tree-55 = editor-04 |
| P3 | viewers-74 to 76 = editor-65 to 67; shell-26, shell-27 = editor-44, editor-45; tree-57, tree-58 ≈ editor-25 |
| P4, with parts from P1 and P8 | quit: shell-120, tree-50, git-19 |
| P5 | vault-98, 99, 102 = git-20 to 24; vault-101 = git-28; editor-79 = vault-04; shell-10 to 13 ≈ vault-03, 05, 07 |
| P5 with P8 | vault-100 = git-29 |
| P6 | tree-59, tree-60 = viewers-36, viewers-42; viewers-12, viewers-45 ≈ tree-26 |
| P7 | viewers-77, viewers-78 ≈ agent-20 |
| Foundation | vault-103 = shell-121; vault-18, vault-19 ≈ agent-07 |

#### 8.4 Mistakes of the old app not to copy

- Escape or a click outside the conflict dialog overwrites the other version (editor-59), and so does Enter in the diff (editor-63). Closing must change nothing.
- A confirmation says "permanently delete" for something that goes to the trash (shell-114).
- A vault is registered before it is checked.
- `[Text](cerbo://` opens the picker only after the closing bracket (editor-21).
- The question about an outside change takes the keys of somebody who is typing, and a stored API key goes to the server that is entered next: see 3.10.

#### 8.5 After the parallel part

The integrator builds the whole app, writes `app_*` and `smoke` tests, runs the coverage program, and then checks every entry marked ≈ by hand. Behaviour that differs on purpose is a requirement of `native-desktop-ui` in this change, not a delta of the older spec, because the older specs still bind `cerbo-desktop`: raw HTML as text, PDF outside the app, `[[Title]]` as text, the toolbar text superseded by `desktop-window-toolbar`, the mistakes of 8.4, and the ids left out below.

### 9. Left out

12 of 459 ids, so 447 are planned: 97 %. The allowance is 45; the other 33 are a reserve for what turns out not to work.

The last full run of 2026-12-31 covered all 447: every id without a test is in this table.

| Id | Why |
|---|---|
| viewers-62, 63, 64 | the drawn schema of an ontology. Rune has no layered graph layout; it would have to be written. The tree, the card and the search show the same facts |
| editor-33, editor-34 | finding a page by the title in `[[Title]]`, and the choice between equal titles. Only `[Text](cerbo:///<uuid>)` is an internal link (user, 2026-12-31), and a uuid names one object. Their code and tests are removed |
| shell-34, 37, 38 | moving and resizing the frameless window, round corners. They are switched on in Rune, but no test without a real compositor can prove them, so they do not count. Rune also draws a hairline border the spec forbids. Check by hand |
| shell-82 | handing a link to the running window. Links from other programs go to the old app, which stays the registered handler. A link given at start works (shell-81) |
| tree-33 | adding a missing heading to a page. No client does this today, and it would belong in `core` |
| viewers-99 | the PDF viewer, with all pages and zoom. Rune can draw PDF only on macOS, so a PDF opens in the system's program |
| shell-184 | `--info` and `--debug` on the command line. `cerbo vault list` lists the vaults, About names the folders, and `--debug` only turned on backtraces |

If time runs out, drop in this order, and nothing else without asking the user:

1. editor-21: new behaviour the old app never had
2. viewers-20, viewers-21, viewers-16: meaning and units of database columns
3. git-25, git-26, git-27, vault-24, vault-25: rare cases of clone and migration
4. tree-37: query nodes in a view; they stay visible, without results
5. shell-52, shell-53: windows under 700 px

A dropped id also changes its requirement in `specs/native-desktop-ui/spec.md`. That is 12 more, 24 in all, still inside the 45. Never drop: writing and saving, outside changes, search, links, the tree with drag and trash, vault switching, databases, canvases, agent chat with approvals, commit and sync.

## Risks / Trade-offs

| Risk | Answer |
|---|---|
| The contract of section 3 lacks something | The prototype's tree and editor run on it as the first two plugins; what they and the trials missed was added |
| 200 KB stays above 8 ms once tables are drawn | It does not: 5.2 ms at 200 KB, 2.2 ms with 137 tables and pictures (5.2). A long page with many tables is the slowest, so a change to the preview or to what is drawn in lines needs a new measurement |
| A change is lost when the app quits or while git runs | The rules of 3.6, and a test for each feature that writes. A review found places that did not follow them; they are fixed (task 10.9) |
| A dialog, a shortcut or a slow disk takes a key that was meant for something else | The rules of 3.10 and 3.11. Tests type in a page of the whole app with the letters that are shortcuts elsewhere, and right after asking for a new page |
| All eight need the same change in the shell | The integrator has no package and only serves requests |
| Rune panics on a wrong handler type | Decision 1, and a test for each interactive element |
| Old and new app run on one vault | The compare before writing, the watcher, and the app lock; smoke test 5 runs two windows on one vault |
| The pinned Rune has a bug we cannot work around | Decide with the user: patch the pin or drop the id |

## Migration Plan

`cerbo-desktop` stays the main app and the handler of `cerbo:` links, and both work on the same vaults. Vault files, `ui.toml` and the daemon protocol do not change, so going back means starting the old app. Replacing it is a change of its own.

## Known differences

Small things that look different from the old app, because Rune's kit fixes them:

- the icons of tree rows are 16 px, not 14 px;
- dialogs stand in the middle of the window, not 12 % from its top;
- the dot of a connected agent has the primary colour, not emerald;
- the menus of the toolbar list only what works now, without greyed entries;
- in the quit question, a vault whose git status cannot be read counts as not committed: the app tries the commit and says when it fails.

Differences in what the app does are requirements in `specs/native-desktop-ui/spec.md`, not in this list.

## Sources

- [Rune](https://github.com/anomalyco/rune): the pinned revision, read as source
- [cargo-nextest: why process-per-test](https://nexte.st/docs/design/why-process-per-test/) for section 6.2
- [notify](https://github.com/notify-rs/notify), [notify-rust](https://github.com/hoodie/notify-rust), [ureq](https://github.com/algesten/ureq) for the backend
- [Mesa llvmpipe](https://docs.mesa3d.org/drivers/llvmpipe.html), the family of software drivers the smoke tests need
