# Native UI toolkit for Cerbo: research

Date: 2026-12-30. Status: research only, nothing was prototyped.

Question: which Rust toolkit could replace the Tauri + Svelte UI, with GPU
rendering, no HTML in the main UI, a fast start and a small install, while
custom object types with custom viewers (often easiest to port as HTML) stay
quick to write?

Each fact is marked by origin: **measured** here, **source** (read in the
project's code, docs or release list) or **claimed** (a project's own statement,
not checked).

## Conclusion

1. Prototype on **Rune**, the toolkit OpenCode Desktop was rewritten with. It is
   the only candidate whose own repository covers Linux Wayland, Android, rich
   text editing, Markdown, Mermaid and a node graph.
2. Keep **GPUI + GPUI Kit** as the fallback. It is more mature and has the
   stronger code editor, but Android is a third-party project and its webview
   does not work on native Wayland.
3. Do not decide on a full rewrite before a spike of the Markdown editor. That
   is the largest risk with either toolkit.
4. Define viewers as a contract with two kinds, native and HTML. HTML viewers
   run in an optional web engine that is loaded on first use.

## What has to be replaced

| Part | Size (measured) |
|---|---|
| Frontend (`src/`, without tests) | about 49,000 lines |
| E2E suite (WebDriver) | about 18,000 lines, 93 spec files |
| Tauri backend (`src-tauri/src`) | about 6,600 lines |
| `core`, `cerboid`, `cli` | about 108,000 lines, stay as they are |

The backend is already separate, so this is a UI rewrite and not an app rewrite.
The hard parts are those that lean on web libraries:

| Feature | Library today | Native replacement |
|---|---|---|
| Markdown editor with live preview | CodeMirror 6 | the main risk, see below |
| Canvas | xyflow | Rune has a `node-graph` widget; not compared feature by feature |
| Mermaid | mermaid.js | `rune-mermaid`; diagram coverage not checked |
| Diff | git-diff-view | diff component in both Rune and GPUI Kit |
| Database grid | own Svelte grid | virtualized tables in both |
| PDF | pdf.js | no native equivalent looked for; a candidate HTML viewer |
| Ontology graph | cytoscape | a candidate HTML viewer |

## What the webview costs today

Measured on a Nix build of 0.2.18:

| Item | Size |
|---|---|
| `cerbo-desktop` with all dependencies | 1,183 MiB |
| of which the WebKitGTK closure | 834 MiB |
| Dependencies left without WebKit and GTK | about 428 MiB |
| `cerbo-desktop` binary | 60 MiB |
| ONNX Runtime + OpenVINO (semantic search, not UI) | 222 MiB |

- A native UI would roughly halve the install, to an estimated 0.5 GiB. Some
  paths overlap, and a GPU stack would add a little.
- The next large item is then ONNX Runtime with OpenVINO. A UI rewrite does not
  touch it. It can be shrunk or made optional now, independently.
- Startup time and memory of the current app were not measured.

## The reference: OpenCode Desktop

- It is a Rust rewrite on [Rune](https://github.com/anomalyco/rune), a toolkit by
  the same company, not on GPUI. Its code is in `packages/desktop` of the
  [main repository](https://github.com/anomalyco/opencode); the separate
  `opencode-rune` repository was archived on 2026-12-16 (source).
- "10 to 100 times faster and lighter" is claimed, with no method given.
- It is not small on disk. The 2.7.0 Linux packages are 154 to 192 MB (source).
  An [independent test](https://news.sulat.com/2026/11/28/opencode-rune/) of an
  earlier dev build found 505 MB installed against 827 MB for Electron. The
  bundled CLI was 295 MB of that.
- A small Rune app shows the toolkit's own weight better:
  [hokum](https://github.com/anomalyco/hokum) is a 45.6 MB binary and a 15.8 MB
  `.deb` on Linux x64 (source).

## Candidates

| | Rune | GPUI + GPUI Kit | Slint | Iced | Blitz / Dioxus Native | Freya, Floem, Xilem, egui |
|---|---|---|---|---|---|---|
| GPU rendering | yes | yes | yes | yes | yes | yes |
| Version | git, `0.0.0-dev` | 0.3 / 1.2 | 1.19 | 0.14, "experimental" | 0.3 beta | pre-1.0 |
| Android | in its own repo | third-party `gpui-mobile` | yes | not found | runs, limited system integration | egui yes; others not checked |
| Rich text editing | rich blocks and marks | code editor, 200K lines (claimed) | plain `TextEdit` only | not checked | not checked | Freya has building blocks |
| Ready widgets | large kit | 75+ | good basic set | basic set | HTML/CSS | varies |
| HTML without a browser | no | simple HTML | no | no | HTML/CSS, no JavaScript | no |
| Licence | MIT | GPUI Apache-2.0 | GPL, royalty-free or paid | MIT | Apache-2.0/MIT | permissive where checked |
| Verdict | **spike first** | **fallback** | no editor base | no editor base | HTML viewers without JS | too much to build |

### Rune

For (source):

- One repository covers Linux (Wayland, X11), macOS, Windows, Android, iOS and
  the web. The Android host has IME composition, selection handles, TalkBack,
  the system file picker and insets.
- `rune-edit` has headings, lists, quotes, code blocks, inline marks, mention
  pills, several carets and undo. There is also a separate code editor.
- Every app can run headless: render PNGs, dump the element tree, take scripted
  input. That is a base for replacing the WebDriver suite.

Against (source):

- The repository was created on 2026-10-22. It took about 7,100 commits in the
  last 30 days, has no stable release, and must be pinned to a commit.
- One person wrote most of the commits. Outside pull requests are not accepted.
- `TextEdit` stores text as one contiguous string. Rune's own study found typing
  took 12 ms a key in a 50 KB note and 46 ms in a 200 KB one, over the 8.3 ms
  budget of 120 Hz. Per-paragraph layout has landed since; no newer numbers were
  found. One field per block took 0.8 and 2.6 ms.
- No ready equivalent of CodeMirror's live preview is in the toolkit. Two apps
  built one on it: see the update at the end.

### GPUI + GPUI Kit

- GPUI drives Zed; [GPUI Kit](https://github.com/longbridge/gpui-kit) reached 1.0
  on 2026-12-14 and is used in a commercial app (claimed).
- The editor keeps text in a rope and has wrapping, folding and Tree-sitter
  highlighting. Its line decorations cover backgrounds and gutter icons. Mixed
  font sizes and block widgets, which live preview needs, were not found.
- [gpui-mobile](https://github.com/itsbalamurali/gpui-mobile) has Android IME and
  TalkBack, but it is a separate project with one maintainer to depend on.
- The Linux [webview](https://gpui-kit.com/docs/webview/) needs the whole app to
  run on X11 or XWayland.
- `gpui-shell` lets a shipped app load panels as JavaScript, which is a second
  way to do custom viewers without HTML.

## Custom viewers

Today a viewer is a folder with a `viewer.ts`: an id, `matches(object)`, a
priority and a lazily loaded component. The same shape carries over:

- **Native viewer**: a Rust module compiled into the app. For pages, databases,
  canvases and images.
- **HTML viewer**: a folder with a manifest and an `index.html`. It gets the
  object and its actions through a small message API, with no direct access to
  the vault. For quick ports, PDF and graphs.

### Showing HTML inside a native window

| Way | Native Wayland | Android | Notes |
|---|---|---|---|
| Chromium (CEF) in a separate process, frames drawn as a texture | yes, by dmabuf | no | what OpenCode does; engine downloaded on first use |
| System webview as a child window (`wry`) | no, X11 only | separate work | covers menus and dialogs above it |
| WebKitGTK in a nested compositor (`gpui-webview`) | yes | no | GPL-3.0, no IME or touch, one-person project |
| WPE WebKit or Servo as a Wayland subsurface | possible in Rune | no | nobody was found doing it; the engine is ours to integrate |
| Separate webview window | yes | not applicable | simplest, but not inline |
| Blitz drawn into a texture | yes | probably | light, no JavaScript |

- The first way is the best fit for the desktop. OpenCode's client crate
  (`browser-pane`) and engine (`browser-engine`) are MIT and written for Rune, so
  they can be studied or reused. They do much more than a viewer needs.
- In OpenCode the Linux engine passes GPU frames over a socket and falls back to
  plain pixel copies (source). It was not run here.
- On Android, Rune's native view slot is not supported (source). Its surface is an
  ordinary Android `View`, so placing the system `WebView` over it looks
  possible, but this is an inference and needs a test.
- With Nix, the engine should be an optional package, not a runtime download.

## Next step: a spike

Build one window on Rune, and repeat the editor part on GPUI Kit if it fails:

1. Open a real vault through `cerbo-core`, with the page tree and one page.
2. Edit a 50 KB and a 200 KB page with live preview: headings, hidden syntax, a
   wikilink, an inline image, a table.
3. Show one HTML viewer inline on Wayland with a menu open above it.
4. Run the same page on a Pixel, with the keyboard and an IME.
5. Measure cold start, memory, binary size and Nix closure, next to today's app.

Continue if typing stays under 8 ms at 200 KB, live preview needs no fork of the
toolkit, and the phone build is usable. Otherwise switch to the fallback.

Two pieces of work pay off whatever the outcome:

- The HTML viewer contract. It can be built in the current app with a sandboxed
  iframe, and those viewers move over unchanged.
- Moving UI logic from TypeScript to `cerbo-core`, such as tree order, link
  handling and search ranking.

## Not verified

- Nothing was built or run: no toolkit's speed, memory or size was measured here.
- "Not found" means not found in docs, code listings and search, not proven
  absent. Slint, Iced, Freya, Floem, Xilem and egui were only surveyed.
- One 2026 survey of Rust GUI libraries could not be opened (HTTP 403).

## Update, the same day: the ecosystem and the spike

**Who uses Rune.** GitHub code search finds about 1,480 `Cargo.toml` files that
name Rune's repository; the same search finds 33,344 for `gpui` and 6,176 for
`gpui-kit`. A sample of 254 hits held 195 separate repositories, 142 of them
created since October and 50 with 100 stars or more. There is no usable release
on crates.io, so apps pin a commit. Android apps on it are rare and small.

The closest to Cerbo are [Pica](https://github.com/isitlive/pica) (Apache-2.0,
Markdown with live preview) and [quire](https://github.com/bjarneo/quire) (MIT,
a folder of Markdown files). Both are small projects.

**The spike.** Steps 1 and 5 above, and the editor of step 2 without images and
real tables, are built in `cerbruno/`; its README has the numbers. Live preview
needed no fork of the toolkit. A key takes 2.4 ms at 50 KB and 10–11 ms at
200 KB, over the 8 ms limit set above. The HTML viewer (step 3) and the phone
(step 4) are not tried yet.
