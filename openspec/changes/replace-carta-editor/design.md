# Design

## Context

Measured 2026-12-18. The page is the 137 KB fixture `e2e/fixtures/large-page.ts`.
Times in the app were taken in the built `cerbo-desktop` with a temporary
WebDriver profiling spec, on Xvfb.

**Opening the page** (from a small one, preview):

- Main-thread blocks of about 0.8 s, 0.8 s and 0.3 s, in that order.
- Carta's hidden write `Input` sets a 438 KB and then a 1.9 MB `innerHTML` on
  `.carta-highlight`. That is a shiki highlight of the whole text, done while
  the preview is shown.
- The `Renderer` runs `renderSSR` (remark, no highlighting) and, 300 ms later,
  `render` (remark and shiki). Each is a full parse, and each sets a 450 to
  750 KB `innerHTML`.
- `observeTables` reads `scrollWidth` 1986 times, each read after a
  `toggleAttribute`, which takes 450 to 670 ms of forced layouts.

**Leaving the page** for a small one: one block of about 0.7 s, including a
further 1.9 MB `innerHTML`.

**Parse time** of the same page in Bun/JSC, with no DOM:

| Parser | Time |
|---|---|
| Carta remark (`renderSSR`) | ~370 ms |
| Carta remark with shiki and plugins (`render`) | ~430 ms |
| micromark with GFM | 286 ms |
| marked | 21 ms |
| markdown-it | 18 ms |
| md4c-wasm | 2 ms |

**Baseline of `e2e/specs/editor/page-switch-timing.e2e.ts`** on current Carta
(2026-12-18, Xvfb, built `cerbo-desktop`; budgets are 300 ms to text, 200 ms
frame gap on open, 100 ms on leave):

| Switch | Text visible | Longest frame gap |
|---|---|---|
| small → 137 KB, preview | 1179 ms | 1178 ms (36 frames in 3 s) |
| 137 KB → small, preview | 1201 ms | 1200 ms |
| small → 137 KB, Write (plain textarea) | 127 ms | 127 ms |
| 137 KB → small, Write | 27 ms | 45 ms |

**After the replacement** (2026-12-19, same Xvfb setup, `CERBO_SWITCH_BUDGET=1`;
Xvfb stands in for the reference machine, whose numbers are still to be recorded):

| Switch | Text visible | Longest frame gap |
|---|---|---|
| small → 137 KB, preview | 77 to 78 ms | 74 to 76 ms |
| 137 KB → small, preview | 65 to 72 ms | 65 to 72 ms |
| small → 137 KB, Write | 52 to 56 ms | 53 to 61 ms |
| 137 KB → small, Write | 14 to 15 ms | 17 ms |

All budgets hold in 3 of 3 runs. A first version set the 137 KB HTML in one
go: one block of 200 to 211 ms, over the 200 ms gap budget. The preview now
renders the page in pieces of about 12 000 source characters
(`renderChunks`, cut at top-level block boundaries) and puts them into the DOM
one per animation frame when a page opens; a re-render of the open page
replaces the DOM at once, and unchanged HTML leaves the DOM alone.

The first frame gap is the first of several blocks (the temporary profile above
saw about 2 s of blocking in total); the spec records the longest gap only.

**Code that depends on Carta:**

- `PageEditor.svelte`
- the plugins: `wikilink-plugin.ts`, `mention-plugin.ts`, `mermaid-plugin.ts`, the task-list plugin
- `WikilinkAutocomplete.svelte` with `link-picker.ts`
- `editor-attachments.ts`
- `editor-performance.ts` and `PlainMarkdownInput.svelte` (the plain-textarea fallback for pages of 50 KB and more)
- `agent/markdown.ts` and `AgentMarkdown.svelte`
- the `.carta-renderer` lookups in `+layout.svelte`

21 e2e spec files select `.carta-input` and `.carta-renderer`.

The change `improve-editor-experience` (not archived) owns
`editor-input-performance`, `editor-attachment-drop` and
`editor-position-restore`. Their behaviour is kept; only their implementation
moves.

## Goals / Non-Goals

**Goals:**

- Meet the budgets of `page-open-performance` on the 137 KB page, and keep the
  16 ms typing budget of `editor-input-performance` without a size fallback.
- Write mode is a live preview editor (`live-preview-editing`). Preview mode
  renders with markdown-it (`markdown-rendering`).
- Drop Carta from the app, the agent chat included.
- Keep every editor feature Cerbo has now:
  - the link, emoji and mention pickers;
  - attachment drop and paste;
  - caret and scroll restore;
  - the outline and scroll sync;
  - task toggling;
  - the external-change dialog;
  - autosave;
  - the hotkeys;
  - phone layout.

**Non-Goals:**

- A third "source" mode, WYSIWYG on ProseMirror, or rendering in Rust.
- Changing the markdown stored in `page.md`, or adding markdown syntax.
- Editing tables cell by cell in Write mode. A table is shown as a grid and
  edited as markdown once the caret is in it.
- Collaborative editing.

## Decisions

### D1. CodeMirror 6 is the Write mode

One `EditorView` per `PageEditor`, wrapped in our own Svelte component
`MarkdownEditor.svelte`. It uses:

- `@codemirror/lang-markdown` with the GFM extensions of `@lezer/markdown`;
- `@codemirror/language-data` for fenced code, with languages loaded lazily;
- history, `drawSelection`, `EditorView.lineWrapping`;
- our own extensions (D2 to D6).

CodeMirror draws only the lines in and near the viewport, and Lezer parses
incrementally in the background, giving up after a time budget. A 137 KB page
therefore costs about what a small one does, and `PlainMarkdownInput` and
the 50 KB / 40 KB thresholds are removed.

Each page gets its own `EditorState`, swapped into the view with
`view.setState`. The view's DOM stays and nothing is re-highlighted on leave.
The states of the last few pages are kept in an LRU (8 pages), so undo
survives page switches within a session.

*Alternatives:*

- Keep Carta and patch it: this removes the freezes but keeps remark (300 ms)
  and the large-page fallback.
- Tiptap or Milkdown: speed depends on the node count, and serializing back to
  markdown would rewrite the user's text.
- Our own `contenteditable` editor: IME and Android input are the hard part
  that CodeMirror already solves.

```mermaid
flowchart LR
  md[page.md text] --> state[EditorState per page]
  state --> view[EditorView: visible lines only]
  view --> lp[live preview decorations]
  md --> mdit[markdown-it render once]
  mdit --> prev[Preview DOM]
  prev --> lazy[shiki / mermaid / tables near viewport]
```

```
page.md ──► EditorState ──► EditorView (viewport) ──► live-preview decorations
   │
   └──────► markdown-it (once) ──► Preview DOM ──► lazy shiki / mermaid / tables
```

### D2. Live preview: our own extension over the Lezer tree

A `ViewPlugin` walks `syntaxTree(state)` over `view.visibleRanges` only, and
builds:

- `Decoration.replace` for syntax marks: `HeaderMark`, `EmphasisMark`,
  `CodeMark`, `LinkMark` and `URL`, `QuoteMark`, `ListMark`, the code fences,
  and the table delimiter row and pipes;
- `Decoration.mark` for styles: heading levels, emphasis, inline code, links.

What is revealed depends on the element:

- An inline element (emphasis, link, inline code, mention) is revealed while
  the selection touches it.
- A block element (heading line, code fence lines, table, image line) is
  revealed while the selection touches the block.

The plugin rebuilds on `docChanged`, `viewportChanged` or `selectionSet`. Only
the visible ranges are walked, so it stays inside the typing budget.

Revealing on touch means the caret is never inside a hidden range, so
`atomicRanges` is not needed. That is what lets the arrow keys walk into a
link (spec "Caret moves over hidden marks").

Prior art read, not taken as a dependency:

- `codemirror-rich-markdoc`: hides by class and has no images.
- Silkdown: React wrapper; its core is close to D2.

We own the extension because the widgets are Cerbo-specific (D3) and these
projects are small.

Sources:

- [CodeMirror decoration example](https://codemirror.net/examples/decoration/)
- [Hide markdown syntax (forum)](https://discuss.codemirror.net/t/hide-markdown-syntax/7602)
- [Hiding pieces of code](https://discuss.codemirror.net/t/hiding-pieces-of-code-and-making-them-non-interactive/5433)
- [codemirror-rich-markdoc](https://github.com/segphault/codemirror-rich-markdoc)
- [Silkdown](https://sveltethemes.dev/magarcia/silkdown)

### D3. Widgets for Cerbo syntax

Each widget is a `WidgetType` with `eq()`, so CodeMirror reuses its DOM when
it scrolls back into view.

- **Cerbo links and wikilinks.** A custom inline parser extension for `[[…]]`
  is added to `@lezer/markdown`. `cerbo:` links are recognised by URL. The
  link text is styled resolved or broken from `app.vaultObjects` and
  `pageTitles()`, and a change to the object list redraws through a
  `StateEffect`. Ctrl/Cmd-click opens the target, after the autosave flush
  that `PageEditor` already does on leave.
- **Mentions** `[Text]{prefix:Type}`: an inline parser extension. They are
  styled like the preview's mention and revealed on touch.
- **Images:** a block widget below the image line, with the same source
  resolution as the preview (`asset:`, pending, not downloaded), taken out of
  `wikilink-plugin.ts` into a shared `cerbo-images.ts`.
- **Task boxes:** a replace widget for `[ ]` and `[x]`. A click dispatches a
  one-character change and keeps the selection.
- **Tables:** a block replace widget that renders the table through the D5
  renderer while the caret is outside it.

### D4. Code in Write mode: Lezer languages; in Preview: shiki

Fenced code in CodeMirror is highlighted by the Lezer grammars of
`@codemirror/language-data`, through a `HighlightStyle` per theme. The style
is tuned to the material-theme lighter and palenight colours the preview uses.
This highlighting is incremental and covers only the viewport.

Running shiki inside CodeMirror would mean tokenizing whole blocks again on
each edit, outside Lezer's incremental tree. The trade-off is that the colours
are close to the preview's but not identical.

### D5. One markdown-it renderer for the preview and the chat

`src/lib/markdown/render.ts` exports `createRenderer(options)`. It uses
markdown-it with `linkify` and `typographer: false`, and these plugins:

- `markdown-it-emoji` (shortcodes);
- `markdown-it-anchor`, with the slug function the outline uses;
- our own `taskList` rule: `<input type=checkbox data-task-index=N>`, so
  toggling by index keeps working;
- our own `wikilink` and `mention` inline rules, ported from the mdast
  transformers;
- a `cerboLink` renderer rule on `link_open` and `image`: resolved or broken
  classes, `asset:` sources, pending and not-downloaded marks;
- `fence`: `mermaid` becomes `<div class="mermaid-block">` for the existing
  `observeMermaid`, and any other language becomes `<pre data-lang>` holding
  escaped code, for D6.

The page preview uses `createRenderer({ page: true })`, which adds the object
lookups and `data-task-index`. The agent chat uses
`createRenderer({ page: false })` and passes the result through the existing
`sanitizeAgentHtml`, which is unchanged.

The preview renders synchronously once per open and again only on a content
or lookup change. There is no debounced second pass and no hidden renderer in
Write mode: the preview DOM exists only while Preview is shown.

Top-level children of the preview get `content-visibility: auto`, with
`contain-intrinsic-size: auto 2em`, so WebKit lays out and paints only what
is near the viewport. WebKit has supported this since Safari 18. Its known
issues are with `<details>` and with SVG text, so mermaid blocks are left out.

Sources:

- [markdown-it](https://github.com/markdown-it/markdown-it)
- [parser benchmarks](https://github.com/mgenware/node-markdown-parser-performance)
- [caniuse content-visibility](https://caniuse.com/css-content-visibility)
- [WebKit bug 277573](https://bugs.webkit.org/show_bug.cgi?id=277573)

### D6. Lazy shiki in the preview

An `IntersectionObserver`, with a margin of one viewport, watches
`pre[data-lang]`. When a block comes near the view it is queued. The queue is
worked off in `requestIdleCallback` chunks of at most 8 ms, falling back to a
`setTimeout` of 0 where the callback is missing.

- Each block is highlighted with a shiki highlighter made once, using the
  fine-grained bundle with the languages loaded on demand.
- Highlighted HTML is cached by language, code and theme, so a re-render of an
  edited page reuses unchanged blocks.
- A theme change re-highlights only the visible blocks and lets the rest go
  lazily.

`shiki` becomes a direct dependency, since it came through Carta before.

### D7. Tables measured in one pass

In `markdown-tables.ts`, `watchSizes` and the `ResizeObserver` callback
collect `scrollWidth`, `clientWidth` and `scrollLeft` for every wrapper
first, then toggle the attributes. Attributes are set only when they differ,
and the writes run in one `requestAnimationFrame`. This takes the measuring
from about 2000 forced layouts down to one per pass.

The same module serves the Write-mode table widget and the agent chat.

### D8. Pickers and input features on CodeMirror

- **Link picker** (`[`, `[[`, `(cerbo://`), **emoji** (`:`) and **mentions:**
  the trigger detection of `link-picker.ts` runs in a `ViewPlugin` on the text
  before the caret. The existing Svelte dropdown is positioned with
  `view.coordsAtPos`. Insertion is a single `dispatch`, so it is one undo step.
  `@codemirror/autocomplete` is not used: the pickers keep their search field,
  filter rules, test ids and phone layout.
- **Attachment drop and paste:** `EditorView.domEventHandlers` hand the event
  to the existing pipeline in `editor-attachments.ts`. Its `insertText`
  becomes a `dispatch` at `view.posAtCoords(drop point)` or at the selection.
  The drop caret uses `coordsAtPos`.
- **Caret and scroll restore:** the stored offsets are markdown offsets, the
  same as today, so `cursor.toml` keeps its format. They are restored with
  `EditorSelection.cursor` and `EditorView.scrollIntoView` plus a stored
  `scrollTop`.
- **Outline:** headings come from the Lezer tree in Write mode, and from the
  anchors in Preview. Jumping uses `scrollIntoView` and an element scroll, as
  now.
- **Hotkeys:** `Esc` and `i`/`Ctrl+I` stay in `PageEditor`. CodeMirror's
  keymap gets `Esc` only when no picker is open.

### D9. Stable test hooks

The editor content gets `data-testid="page-editor-input"` (`.cm-content`) and
the preview gets `data-testid="page-preview"`. e2e helpers move to them in one
pass, and no spec selects `.cm-*` or `.carta-*` classes.

Typing in e2e goes through WebDriver keys into `.cm-content`. The
`setValue` shortcuts that wrote to the textarea become a helper that
dispatches through a test-only `window.__cerboEditor` hook. The hook is
present in every build: the e2e runs the normal nix-built app and the project
has no separate e2e build flag, and the view gives no access beyond what the
page's own DOM (and so any script in the window) already has.

### D10. Order of work

The change is done in steps:

1. Renderer first (D5 to D7), switching the preview and the chat.
2. CodeMirror editor next (D1, D8), with plain styling.
3. Live preview (D2, D3).
4. Remove Carta last.

Every step leaves the app working and the e2e suite green, which makes each
step reviewable and lets the budget test (task 1) show which step moved
which number.

## Risks / Trade-offs

- **[Android IME]** CodeMirror has a run of Android keyboard fixes and some
  open reports: Samsung keyboard with autocomplete, backspace next to
  widgets.
  - **Mitigation:** widgets stay off the line under the caret (D2); the
    pickers are ours, not `@codemirror/autocomplete`; manual checks on the
    user's Pixel 6 and 7 with Gboard are in tasks.
  - Sources: [CodeMirror view changelog](https://cdn.jsdelivr.net/npm/@codemirror/view@6.43.0/CHANGELOG.md), [Backspace next to a widget on Android](https://discuss.codemirror.net/t/cant-backspace-on-empty-line-with-widget-on-android-in-cm6/3557), [Autocomplete stuck on Android](https://discuss.codemirror.net/t/autocomplete-gets-stuck-and-permanently-breaks-enter-key-when-quickly-backspacing-on-android/9514).
  - **Manual check on the Pixel 6 and 7 (task 5.2, still open).** Build the APK
    (`nix develop .#android`, then
    `bun tauri android build --apk --target aarch64 --debug`; the plain build
    gives an unsigned release APK that a phone will not install) and install
    it on both phones with
    Gboard as the keyboard. Open a page in Write mode and note pass/fail per
    phone:
    1. Typing a sentence with suggestions on: tapping a suggestion replaces
       the word once, no doubled or lost letters, caret stays after it.
    2. Swipe typing: a swiped word lands whole, with the space, in the
       middle of a line and at the end of the page.
    3. Backspace right after a `[link](url)` and right after an image: it
       deletes one character or the whole syntax, never freezes, never skips
       to the line above. Repeat on an empty line below an image, and with
       fast repeated backspace.
    4. Enter in a list and in a task list continues the list; Enter on an
       empty item ends it.
    5. The pickers (slash menu, wiki-link, emoji or whatever the editor
       offers): they open, every option is reachable and tappable above the
       keyboard, choosing one inserts it, and typing after it still works.
    6. Task ticking: tapping a checkbox in Write mode toggles `[ ]` and
       `[x]` once per tap, without opening the keyboard or moving the caret.
    7. Syntax hiding: moving the caret by tap onto a heading, bold text and
       a link reveals its syntax and moving off hides it again, with no
       jump of the line under the finger.
    8. The caret stays above the keyboard while typing at the bottom of a
       long page; the page scrolls to its last line.
    9. Font scale at the largest system size: the toolbar and pickers still
       fit; select, copy and paste with the long-press handles work.
    Any failure becomes a new task in section 5 of `tasks.md`.
- **[Code colours]** Code in Write mode (Lezer) and in Preview (shiki) is
  close in colour, not identical. Accepted (D4).
- **[Rendering parity]** The ported plugins may render edge cases differently
  from remark.
  - **Mitigation:** a golden test renders the fixture page and the test
    vault's pages with both renderers while Carta is still installed (task 2)
    and compares their structure after normalising whitespace and attributes.
- **[`content-visibility` in WebKitGTK]**
  - Find-in-page does not see skipped content. Cerbo has its own search, so
    this is not a problem.
  - Mermaid SVG is excluded from it.
  - The scrollbar can jump while sizes settle. `contain-intrinsic-size: auto`
    remembers sizes once seen.
- **[Large e2e churn]** 21 spec files change selectors.
  - **Mitigation:** D9 helpers go in first, while Carta is still in place, so
    the selector change and the engine change land separately.
- **[Live preview edge cases]** These include nested emphasis inside links,
  HTML blocks, and setext headings.
  - **Mitigation:** anything the plugin does not recognise is shown as plain
    markdown, never hidden.
