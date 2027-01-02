# cerbruno

An experimental native desktop app for Cerbo vaults, drawn on the GPU with
[Rune](https://github.com/anomalyco/rune): no webview, no HTML. It lives beside
`cerbo-desktop`, which stays the main app. Both use the same `core` library, the
same vaults and the same daemon, `cerboid`, and can run at the same time.

The program and its Nix package are called `cerbo-rune`; `cerbruno` is the name of the
source.

## Features

- **Pages** open for reading. `Ctrl+E`, `i` or the round button starts writing, with
  the Markdown syntax hidden except where the caret is. Tables, pictures, task boxes
  and code are drawn in both modes, Mermaid diagrams while reading.
- **Typing help**: `[` offers links, `:smi` emoji, `[Berlin]{` types. Files can be
  pasted and dropped into a page.
- **Saving** happens after a short pause, before you open something else and before
  the window closes. If a page changed on disk meanwhile, nothing is overwritten: the
  app shows the difference and asks which text to keep. That question takes no key
  while you are typing. A page or canvas that cannot be saved stays open with your
  changes, the reason and the ways out.
- **Typing ahead**: what you type right after `Ctrl+N` goes into the new page, also on
  a slow disk.
- **Tree** with folders, drag and drop, views, a trash and temporary objects.
- **Search** for objects and text (`Ctrl+P`) and for commands (`Ctrl+Shift+P`), links
  to and from a page, similar notes, and a SPARQL console.
- **Databases** with typed columns, and **canvases** with cards, edges and groups.
- **Agent** tab: sessions, attached pages, approvals, a choice of models, and Agilo.
- **Git**: commit, sync, conflicts, history of an object and of the vault, sign-in.
- **Vaults**: create, add, clone, import, move, rename, and the settings of agents.
- **Ontologies** as a tree with search and a card for each term.

The daemon starts by itself. Without it, pages, search, databases and canvases work;
the agent, git and temporary objects do not.

## Run

In the dev shell, from this directory (it is a Cargo workspace of its own):

```bash
cargo run --release                                  # the last active vault
cargo run --release -- --vault path/to/notes.cerbo
cargo run --release -- 'cerbo:///<uuid>'             # open the object of a link
```

Compiling takes a lot of memory. On a machine where others build too, follow "Builds"
in the main `AGENTS.md`: one build at a time, at most four jobs, and no new build
directories. For example:

```bash
export CARGO_BUILD_JOBS=4
flock /tmp/cerbo-build.lock cargo build --release --locked
```

`--page <uuid>` opens a page of the vault. A link wins over `--vault` and `--page`,
and `cerbo://<vault>/<uuid>` opens the vault it names. Every start has a window of its
own.

`--version` and `--help` print and exit. A wrong argument is an error, and no window
opens.

`--snap view.png` draws one view into a file and needs no display. It works only in a
build for developers: `cargo run -- --snap view.png`, without `--release` (`--theme
dark|light`, `--size 1100x760`, `--scale 2`, `--settle`).

Rune loads Wayland, X11, Vulkan and font libraries at run time. `run.sh` gives
their path to the program, and Cargo uses it for everything it starts. To start the
built binary by hand: `./run.sh target/release/cerbo-rune`.

On a machine without a GPU, set `VK_DRIVER_FILES=$CERBRUNO_SOFTWARE_VULKAN` (from
the dev shell) to draw with software Vulkan.

## Android

The same client is an app for 64-bit ARM phones with Android 8 or later. From the root
of the repository:

```bash
devenv --profile android shell -- cerbruno/android.sh
```

It prints the path of the APK. `crates/android` is the library Android loads; the daemon
runs inside it, with Agilo as the only agent. Vaults are in the storage of the app: make
one, or add one from git over https. Folders, importing and the file manager are not
offered there. Notifications and semantic search do not work on a phone yet.

## Test

Tests with the daemon need the programs of the main workspace. Build them once, and
again after a change there:

```bash
cargo build --locked --manifest-path ../Cargo.toml --target-dir target/daemon \
    -p cerboid -p cerbo --bins --features cerbo-core/test-utils
```

Then:

```bash
cargo nextest run --workspace --locked               # everything
cargo nextest run -p cerbruno-tree --locked          # one feature
```

Use `cargo nextest`, not `cargo test`: each test chooses its own home folder through
the environment, so it needs a process of its own. No test touches your vaults, your
settings or your daemon. A test that needs a missing program fails and says how to
build it.

`tests/smoke.rs` starts the real program on a virtual display and draws with the
processor, so it needs neither a screen nor a graphics card.

Which behaviours of the old app have a test that passes (`parity.toml`):

```bash
export CERBRUNO_COVERAGE_DIR=$(mktemp -d)
cargo nextest run --workspace --locked
cargo run --locked -p cerbruno-testkit --bin parity    # fails below 414 of 459
```

In the last full run (2027-01-02) all 1384 tests passed and 447 of 459 behaviours
(97 %) were covered. The other twelve are left out on purpose, see section 9 of the
design.

Which test proves which scenario of the spec is listed in `coverage.md` of the change
named under Layout.

How fast typing is, and the time budgets for a page of 137 KB. Without
`CERBRUNO_BUDGETS=1` the tests print their times but accept any:

```bash
cargo run --release -p cerbruno-write --example typing
CERBRUNO_BUDGETS=1 cargo nextest run --release -p cerbruno-write --test speed --no-capture
```

## Layout

```
src/              the program and its list of features
tests/            the whole app
crates/backend    vaults, files, index and the link to the daemon; no Rune
crates/shell      the window, its state, and the contract of a feature (`Plugin`)
crates/testkit    a home, vaults and a UI driver for tests
crates/tree       tree, views, trash, temporary objects, creating objects
crates/write      Write mode
crates/read       reading mode, links, pictures, differences between texts
crates/find       search, commands, links to a page, SPARQL, help
crates/vaults     the vaults, clone, import, settings of agents
crates/data       databases and canvases
crates/agent      the Agent tab
crates/git        commit, sync, history, sign-in, ontologies
```

A feature uses `backend` and `shell` and never another feature. The design is in
`openspec/changes/port-desktop-features-to-cerbruno`.

## Measurements

### Typing

One typed character, from the key to a painted frame, without the GPU. Measured on
2026-12-31 with all features, in a release build (`--example typing`, see Test):

| Page | Median |
|---|---|
| 5 KB | 0.4 ms |
| 50 KB | 1.2 ms |
| 200 KB | 5.2 ms |
| 137 KB with a table in each section | 8.2 ms |
| with 137 tables and 137 pictures | 2.2 ms |

The goal is a median under 8 ms at 200 KB. The prototype needed 10 to 11 ms there. Many
tables in a long page cost more than its length: at 137 KB the slowest 5 % of the keys
took 9.9 ms or more. The limit of the spec there is 16 ms.

### Start, memory and size

Measured on 2026-12-31 on a Ryzen 9 7900X with its integrated GPU: release build, a
vault with one page that both apps opened, a headless Wayland compositor at 1100×760.
`cerbo-desktop` is 0.2.21.

| | cerbruno | cerbo-desktop |
|---|---|---|
| Window opens | 40 to 48 ms | 126 to 576 ms |
| Page text is on screen | 67 to 85 ms | 475 to 1107 ms |
| Memory (PSS, all processes with the daemon) | 162 to 170 MiB | 354 to 370 MiB |
| Program | 86 MiB | 49 MiB |

These are ten starts of each app with warm file caches. The memory leaves out the first
start of each series, which took up to 209 and 380 MiB. `cerbo-desktop` starts either in
about 0.5 s or in about 0.9 s; why was not looked into. With all its
libraries the Nix package takes 481 MiB.

## Limits

- It is experimental. Keep a backup or a git remote of a vault you open with it.
- Linux and Android only. The Android app has not been tried on a real phone, only on
  an emulator. The Nix package (`nix build .#cerbo-rune`) runs no tests, and there is no CI
  job.
- Moving, resizing and maximizing the window have not been checked by hand on Wayland
  and X11.
- `--snap` draws no emoji, because it does not wait for the system fonts. The
  window does.

Left out on purpose, or different from `cerbo-desktop`:

- `[Text](cerbo:///<uuid>)` is the only link inside a vault. `[[Title]]` and
  `![[file]]` are shown as plain text.
- Raw HTML in a page is shown as text.
- PDF files open in the system's program.
- Ontologies have no drawn schema.
- A page without a first heading is saved as it is; no heading is added.
- `cerbruno` does not register itself for `cerbo:` links. Links in other programs
  open `cerbo-desktop`.
- A thin border is drawn around the window.
- Delete and Backspace empty the selected cell of a database and remove the selected
  cards of a canvas. They are about the whole object only when nothing is selected.
- Agilo's stored API key is used only for the server it was stored for.
- After a failed save a canvas keeps your changes; `cerbo-desktop` shows the saved
  canvas again. If the canvas changed elsewhere, your changes are added to it.
- A table with a row that has more cells than its header cannot be edited, because
  saving it would cut these cells off.
- Escape in the tree moves the focus to the page, since Tab stays in the rows.
- A vault with a damaged `cerbo.toml` is refused with the reason instead of looking
  empty.
- There is no `--info` and no `--debug`. About shows the version and the paths.

`crates/shell/assets/IBMPlexMono-Regular.ttf` is under the SIL Open Font License, see
`crates/shell/assets/IBMPlexMono-LICENSE.txt`. The icons are from Lucide, see
`crates/shell/assets/lucide-LICENSE.txt`.
