# Inventory: markdown editor

Area: Write mode with live preview, Preview, pickers, links, dropped and pasted
attachments, autosave, changes from outside. It describes what the Tauri
desktop does today, for the port to GTK 4 / relm4 / libadwaita.

How to read it:

- Source files are relative to `src/lib/` unless a path says otherwise; `stores` is `src/lib/stores.svelte.ts`, `PageEditor` is `PageEditor.svelte`.
- e2e names are files in `e2e/specs/editor/` or `e2e/specs/vault/`, without `.e2e.ts`.
- "none (add one)" means no e2e covers the behaviour and the new suite should.
- Weight: 1 small, 2 medium, 3 large. "in core already" needs only a call.
- Where spec and code differ the row says which one to port. Open choices are in section 6.
- Most e2e files run twice, on a desktop and a phone-sized window. The port keeps the desktop run and one narrow-window run where noted.

## 1. Features

### A. Page life cycle in the editor

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| editor-01 | Make a page at once | Ctrl+N / New menu "Note": no dialog. Title "Untitled", slug auto, `virtualPath` = the folder it was started from (null at root). In a sidebar view the page is also added to that view. Order: create, add to view, reload lists, mode = Write, open. A duplicate title is allowed | page-crud: Create page | stores.svelte.ts:1978 `newPage` | page-crud-editor, object-creation, new-page-helpers | 2 | port |
| editor-02 | New page has its title selected | After opening, the H1 text (`/^# (.*)/` on line 1, without `# `) is selected and the editor focused; typing names the page. The creation event of the watcher must not raise the conflict dialog (the initial text is noted as own write) | page-crud: Create page | PageEditor.svelte:143,656; h1-title.ts | new-page-helpers (every spec) | 2 | port |
| editor-03 | Open a page | Push history step (unless back/forward), close diff/history/trash view, `page_read`, show; then reveal in tree, store `lastOpenPage`, load attachments. Default mode of a fresh app is Preview; the mode is global and kept when another page opens. Read failure: error toast, old page stays | page-crud: Read page | stores.svelte.ts:1380 `openPage` | page-navigation | 2 | port |
| editor-04 | Two modes, Write and Preview | Floating button bottom right (`floating-mode`, `data-mode`) on every width; only the active mode exists, the other does no work | page-crud: Unified Editor Interface; page-open-performance: Hidden modes do no work | +page.svelte `modeButton`; PageEditor.svelte | page-preview, typing-latency | 2 | port |
| editor-05 | Ctrl+E toggles the mode | Works also with focus in the editor; caret is stored before leaving Write | object-view-modes; page-crud | stores `toggleEditorMode`; PageEditor `toggleMode` | page-navigation | 1 | port |
| editor-06 | `i` or Ctrl+I enters Write from Preview | Only when no text input has focus and no search, exit prompt or SPARQL console is open. Inside Write, Ctrl+I is italic | page-crud: Keyboard-driven mode switching | PageEditor `handleKeydown` | write-mode | 1 | port |
| editor-07 | Escape leaves Write for Preview | Unless a picker is open (then it only closes the picker). Stores the caret, blurs the editor | page-crud | PageEditor `handleKeydown` | write-mode, link-picker | 1 | port |
| editor-08 | Double click on the rendered page enters Write | Not on a link, button, input, select, textarea, label, editable, sortable column header; the word selection is dropped | page-crud | PageEditor `handlePreviewDblClick` | dblclick-edit | 1 | port |
| editor-09 | Preview scrolls with j/k and Down/Up | 100 px per press, smooth; not with Ctrl/Alt/Meta or Shift+j/k (those switch pages); physical key on a Cyrillic layout | keyboard-shortcuts | +layout.svelte:254 | page-preview | 1 | port |
| editor-10 | Delete the page | Dialog "Delete note?"; moves to `trash/`. Then the first page of `page_list` opens, else the empty state. Text says "permanently delete" although it goes to the trash (code/spec difference; propose fixing the text) | page-crud: Delete page | DeletePageDialog.svelte; stores:2133 | page-crud-editor | 1 | port |
| editor-11 | A deleted page is not written back | A late autosave of a deleted page fails in core ("Object not found: <uuid>") and creates nothing; cancel the pending autosave on delete | page-crud: Deleted page is not resurrected | core/src/object.rs `write_page_content` | none | 1 | port |
| editor-12 | Rename dialog | Current title prefilled and selected, Enter renames, Esc closes, empty title ignored, error shown inside. Writes meta.ttl and the first line of page.md if it is an H1, then reopens the page | page-crud: Rename page | RenamePageDialog.svelte; `updatePageTitle` | owned by the tree area | 1 | port |
| editor-13 | Editing the H1 renames the page | After a successful save, the first line that starts with `# ` (trimmed, anywhere in the text) is compared with the title; when different `page_update_title` runs and lists reload. A page already left is renamed but not reopened. Known defect: a `# comment` in a code block of a page without H1 becomes the title; take the first H1 of the parse instead | page-crud: Bidirectional Title Sync | PageEditor `persistPage`; stores:2210 `extractTitle` | new-page-helpers | 2 | port |
| editor-14 | Page without an H1 | Spec: the backend prepends `# <title>`. Code: `page_write` writes the text as given and returns it unchanged; markdown-tables e2e relies on that (its body has no H1). Port the code's behaviour, keep handling a changed return value (see question 1) | page-crud: Mandatory Title in Markdown | core/src/page.rs `page_write` | markdown-tables (implicit) | 1 | port as code |
| editor-15 | Temporary object in the editor | Read, write and title use the temporary store when it holds the uuid. No attachments list, no reveal in tree, not stored as last page; bar above the editor belongs to the agent area | temporary-objects | src-tauri/src/temporary.rs `ctx_for`; stores `openPage` | other area | 1 | port |
| editor-16 | Memory opens in the same editor | Object types with a page.md (Note, Memory, Ontology, View body) use the same path; Memories count as pages for links | cerbo-link-resolution | page-like.ts; `openTarget` | object-tree-memory-links | 1 | port |

### B. Text editing

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| editor-17 | Markdown is the document | The buffer holds the file's text byte for byte; styling never changes it. Open, move the caret, switch modes and leave: bytes and mtime of page.md and meta.ttl unchanged | live-preview-editing: Markdown is the edited text | MarkdownEditor.svelte | markdown-is-text, page-view-clean | 3 | port |
| editor-18 | Editing one word changes only that word on disk | As the feature says | live-preview-editing: Edit one word | same | markdown-is-text | 1 | port |
| editor-19 | Soft wrap | Long lines wrap; padding 2.5rem 3rem 5rem, line height 1.6; heading scale 1.6 / 1.4 / 1.2 em, h4-h6 bold | none | markdown-editor-state.ts | none | 1 | port |
| editor-20 | Undo and redo | Ctrl+Z, Ctrl+Shift+Z (and Ctrl+Y). Typing is grouped by a pause (about 500 ms); each picker insert, format command, task tick, attachment insert is one step | live-preview-editing | markdown-editor-state.ts | write-mode, typing-latency, link-picker, attachment-drop | 2 | port |
| editor-21 | Undo history per page | Survives Write/Preview toggles and page switches: 8 most recent pages kept; dropped when the text on disk differs from the kept one | none (code) | markdown-editor-state.ts `StateCache` | write-mode | 2 | port |
| editor-22 | Loaded outside text is not undoable | An outside replacement changes only the differing middle, stays out of the undo history, keeps caret and scroll; Ctrl+Z does not bring the draft back | current-page-filesystem-sync | markdown-editor-state.ts | external-change | 2 | port |
| editor-23 | Enter continues lists and quotes | New item with the same marker (next number, `- [ ] ` for tasks); on an empty item removes the marker; Backspace at the item start removes the markup | page-crud: enhanced editor features | CodeMirror `markdownKeymap` | none (add one) | 2 | port |
| editor-24 | Tab and Shift+Tab indent | Whole lines when a selection exists; accepts the entry when a picker is open | none | `indentWithTab` | link-picker (picker part) | 1 | port |
| editor-25 | Formatting toolbar | Above the text in Write only. Buttons in order: Bold, Italic, Strikethrough, Inline code, Link, Bulleted list, Quote. Never takes focus from the text; scrolls sideways when narrow | page-crud | PageEditor `formatButtons` | page-crud-editor | 1 | port |
| editor-26 | Bold, italic, strike, code toggle | Marks `**`, `*`, `~~`, `` ` ``. If the marks stand directly outside the selection they are removed, else added; the selection stays on the text. Empty selection: caret between the marks. Edge: Ctrl+I on `**x**` with x selected sees `*` on both sides and strips one star each | page-crud | markdown-format.ts `toggleWrap` | page-crud-editor | 1 | port |
| editor-27 | Ctrl+B, Ctrl+I | As the buttons; Ctrl+I only inside the editor | page-crud | markdown-editor-state.ts:104 | page-crud-editor | 1 | port |
| editor-28 | Bulleted list and Quote toggle | Prefix `- ` / `> ` on every touched line; removed when all touched lines have it | page-crud | markdown-format.ts `toggleLinePrefix` | none (add one) | 1 | port |
| editor-29 | Link button | `[selection]()` with the caret in the parentheses | page-crud | markdown-format.ts `insertLink` | none (add one) | 1 | port |
| editor-30 | Typing stays fast on a 137 KB page | Budget keydown to paint p95 16 ms; no key lost, also while an autosave runs. Same editor at every size, no plain fallback | editor-input-performance; live-preview-editing: Same editor for every page size | MarkdownEditor.svelte | typing-latency | 3 | port |
| editor-31 | Input methods work | No restyling while a composition (preedit) runs | none (code) | live-preview.ts | none | 2 | port |
| editor-32 | Dotted background in Write | 16 px dot grid behind the text; Preview is plain | none | PageEditor CSS | none | 1 | port (cosmetic, last) |

### C. Live preview (Write mode)

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| editor-33 | Reveal rule | An inline element shows its marks while any selection touches it, boundaries included; a heading, a whole quote, a whole fenced block and a list item's line while touched. Everything else stays styled. Selecting over several elements reveals all of them | live-preview-editing: Syntax hidden away from the caret | live-preview.ts | live-preview | 3 | port |
| editor-34 | Headings without hashes | `#`s and one space hidden, levels 1-6 sized. (e2e: a revealed heading has no `h2` kind) | same | live-preview.ts | live-preview | 1 | port |
| editor-35 | Emphasis, strong, strike, inline code styled without marks | Nested marks work; code is mono in `#c2410c` / dark `#f78c6c` | same | live-preview.ts | live-preview | 2 | port |
| editor-36 | Links shown by their text | Brackets, URL and title hidden. `[text]` and `[text][ref]` stay as written | same | live-preview.ts | live-preview | 1 | port |
| editor-37 | Quotes | All `>` marks (nested too) and one space hidden, left border | same | live-preview.ts | live-preview | 1 | port |
| editor-38 | Bullets | `-`, `*`, `+` drawn as a bullet dot; ordered numbers stay | same | live-preview.ts | live-preview | 1 | port |
| editor-39 | Task boxes | `- [ ] ` drawn as a checkbox; a click flips one character on disk, the caret does not move, one undo step; with the caret on the line the markdown shows | live-preview-editing: Task boxes toggle from the editor | live-preview.ts `toggleTask` | task-boxes | 2 | port |
| editor-40 | Fenced code | Fence marks and info string hidden, the two fence lines 0.6 em high; code lines mono on a tint; caret anywhere in the block shows both fences | live-preview-editing: Code blocks | live-preview.ts | live-preview | 2 | port |
| editor-41 | Code coloured in place | By the fence language, visible part only, within 1 s of showing; unknown language stays plain; light and dark palettes | live-preview-editing: Code blocks highlighted in place | markdown-editor-state.ts | write-mode | 2 | port |
| editor-42 | Arrow keys over hidden marks | From one before a hidden link, Right lands exactly on its first `[` (which reveals it), then goes character by character; after its end one more Right hides it again | live-preview-editing: Caret moves over hidden marks | live-preview.ts | caret-hidden-marks | 3 | port |
| editor-43 | Home and End | Go to the real line ends (before `**`), revealing what they touch | same | live-preview.ts | caret-hidden-marks | 1 | port |
| editor-44 | Click on styled text | The caret lands at the clicked character of the shown text (behind the 4th shown character of `## Section 137` = offset 7), then the marks appear without the caret jumping | live-preview-editing: Click into styled heading | live-preview.ts | caret-hidden-marks | 2 | port |
| editor-45 | Image alone on its line | Caret elsewhere: picture instead of the line. Caret on it: markdown with the picture below. Max height 28em. Hidden below a non-empty selection. Spec text says "below its line" | live-preview-editing: Images shown inline | editor-images.ts, block-decorations.ts | editor-images | 3 | port |
| editor-46 | Image inside a text line | Shown under the line, the line stays | same | editor-images.ts | none (add one) | 2 | port |
| editor-47 | Sources of images | `cerbo:///<uuid>` attachments, `https:` URLs, legacy `assets/<file>`; an unknown attachment asks the object list once more (editor-111) | same; page-attachments | editor-images.ts; markdown/cerbo-images.ts | editor-images | 1 | port |
| editor-48 | Attachment not downloaded | Placeholder `<alt, else title, else Attachment>: not downloaded` with a tooltip; never the LFS pointer | vault-git-lfs | markdown/cerbo-images.ts | vault-git-lfs-offline (preview) | 1 | port |
| editor-49 | Tables as a grid | Selection outside: grid without pipes and dashes, cell markdown rendered. Inside: plain markdown. A click on the grid puts the caret at the table's start | live-preview-editing: Tables readable while editing | editor-tables.ts | editor-tables | 3 | port |
| editor-50 | Links in the grid | Plain click opens nothing; Ctrl/Cmd or middle click opens the address outside | external-links | link-guard.ts | editor-links | 1 | port |
| editor-51 | Cerbo links by target | Resolved: accent, underline. Broken: `#dc2626`, dashed underline. Covers `[t](cerbo:///uuid)` and `cerbo://<own vault>/uuid`; `[[Title]]` stays plain text. Spec still names `cerbo://objects/<uuid>`; code and cerbo-uri-scheme treat it as no object | live-preview-editing: Cerbo links shown by their target | cerbo-links.ts | cerbo-links | 2 | port |
| editor-52 | Ctrl/Cmd+click opens | On primary press, resolved targets only; the page is saved first. A plain click places the caret | same | cerbo-links.ts; PageEditor `links.open` | cerbo-links | 1 | port |
| editor-53 | Link colours follow the vault | Redrawn when pages, titles, objects, views or prefixes change, without touching the text | vault-outside-changes | PageEditor:512 | outside-objects | 2 | port |
| editor-54 | Mentions | `[Berlin]{schema:Place}` shows `Berlin` tinted; tooltip `schema:Place` + newline + IRI. Unknown prefix: `#b45309`, dashed, tooltip `nope:Thing` + newline + `Unknown prefix "nope" in this vault`. Prefix map not loaded: no warning | semantic-annotations: Annotation Rendering | mentions.ts, mention-plugin.ts | mentions | 2 | port |
| editor-55 | Write mode with an on-screen keyboard | Caret stays above the keyboard | live-preview-editing: Live preview on the phone | MarkdownEditor.svelte | phone-write-mode | 1 | skip: phone. Keep one narrow-window run: caret visible at the end of the 137 KB page |

### D. Pickers

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| editor-56 | Link picker opens on `[` | Only by typing, never by moving the caret. `[` or `[[` as typed triggers; what is inserted is always a `cerbo:` link; the query is the text up to the caret on this line | cerbo-link-autocomplete; wikilink-autocomplete | link-picker.ts, editor-pickers.ts | link-picker | 2 | port |
| editor-57 | Where it stays closed | After `!`; after an odd number of backslashes; `[` + space; right after a list marker (`- [`, `1. [`, `> - [`); inside the label of a complete link; inline code; fence lines; fenced blocks | cerbo-link-autocomplete | link-picker.ts:85-200 | link-picker; link-picker.test.ts | 2 | port with the unit tests |
| editor-58 | `](cerbo://` completes only the URL | Label is kept; insertion `cerbo:///<uuid>)`. Spec: opens while typing. Code: the regex needs a `)` before the caret (`\)$`, a leftover of an editor that closed brackets itself), so plain typing never opens it. Port the spec (see question 2) | wikilink-to-cerbo-link-insertion | link-picker.ts:53 | none; unit tests with `)` | 1 | port, fixed |
| editor-59 | Entries | `[Type] Title  virtualPath`; hover text `virtualPath/title`, else the uuid (the spec asks for the full `cerbo:///` address). Search field "Search objects" mirrors the query, read-only | wikilink-autocomplete; cerbo-link-autocomplete | EditorPickers.svelte | link-picker | 1 | port |
| editor-60 | Matching and order | Case-insensitive substring of title, type or path (never across fields); titles that start with the query first; each group by lowercase title in code-point order; 50 at most. Empty query: first 50 | wikilink-autocomplete | link-picker.ts `searchLinkIndex` | unit tests | 1 | port with the unit tests |
| editor-61 | Candidates follow the vault | New object appears, trashed one goes, own page included. Index built once per list change in idle time. Code passes `app.vaultObjects`, which includes temporary objects, although `vaultOnlyObjects` exists for this purpose (see question 4) | cerbo-link-autocomplete; temporary-objects | PageEditor:1061 | none | 1 | port |
| editor-62 | Picker keys | Up/Down wrap, Enter/Tab accept, Escape closes and stays closed for that trigger while typing on. With no result Enter/Tab act on the text. Editor caret and focus do not move | cerbo-link-autocomplete | EditorPickers.svelte | link-picker | 2 | port |
| editor-63 | Insertion | `[Title](cerbo:///<uuid>)`, with `[`, `]` and backslash escaped in the title; caret behind; one undo step back to the typed text | wikilink-to-cerbo-link-insertion | link-picker.ts `insertionFor` | link-picker | 1 | port |
| editor-64 | Mouse choice | Press on a row inserts; focus stays in the editor | same | EditorPickers.svelte | link-picker | 1 | port |
| editor-65 | Other ways to close | Typing `]`; space right after `[`; caret leaves; focus leaves (150 ms) | same | editor-pickers.ts | link-picker | 1 | port |
| editor-66 | No match | Link picker shows "No objects found"; emoji and mention pickers hide | wikilink-autocomplete | EditorPickers.svelte | link-picker | 1 | port |
| editor-67 | Position | Below the caret, above without room, inside the window; 240-420 px wide, list 240 px high | same | EditorPickers.svelte | link-picker, typing-latency | 1 | port |
| editor-68 | Emoji picker | From `:` + 2 characters after a non-word, non-colon character. Names starting with, then containing the text; 40 at most; inserts `:name:`. Not for `10:30`, `https://`, code | page-crud: emoji shortcodes | editor-pickers.ts `EMOJI` | link-picker, typing-latency | 2 | port |
| editor-69 | Mention prefix picker | After `[text]{`: prefixes of the vault, starting with then containing; hover = namespace; inserts `prefix:` | semantic-annotations | editor-pickers.ts `MENTION` | link-picker | 1 | port |

### E. Autosave and leaving

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| editor-70 | Autosave | 800 ms after the last edit; nothing is written when the text equals the last saved text | page-crud: Write page content | autosave.ts; PageEditor:272-319 | page-crud-editor, autosave-leave | 2 | port |
| editor-71 | Changes reach the vault in order | One queue for every vault mutation of the window; index lock waits never freeze the UI | durable-writes | write-queue.ts; page.rs `off_main` | none | 2 | port |
| editor-72 | Unsaved mark | Dot after the title in the toolbar while text is unsaved or a save runs | desktop-window-toolbar | PageEditor:113 | toolbar area | 1 | port |
| editor-73 | Failed save | Error toast (5 s, "Dismiss"); the text stays in the editor and unsaved | durable-writes | stores `savePage`, `setError` | none (add one: read-only vault) | 1 | port |
| editor-74 | Same text writes nothing | core compares; meta.ttl keeps its date; an edit stamps `dateModified` | durable-writes | core/src/object.rs `write_page_content` | page-view-clean | 1 | in core already |
| editor-75 | Own-vault links become local | `cerbo://<own>/<uuid>` is stored as `cerbo:///<uuid>`, foreign ones kept. `page_write` returns the text as sent, not as stored, so the change arrives as an outside change and reloads the buffer. In the port, note the relativized text as own write and patch the buffer directly | cerbo-uri-scheme | core/src/uri.rs `relativize_text` | none (add one) | 1 | port |
| editor-76 | Leaving at once keeps the edit | Another page, another vault, or an opened link within the 800 ms: the pending save is flushed. On a vault switch the flush runs before the vault changes | page-crud | PageEditor:131-137; `runEditorLeaveHooks` | autosave-leave, cerbo-links | 2 | port |
| editor-77 | Quit and window close | Quit runs the same flush; a window manager close waits for it 3 s at most | application-lifecycle | PageEditor:1010-1040; stores `quitApp` | none in this area (add one) | 2 | port |
| editor-78 | Mentions stored on save | annotations.ttl rewritten on every save, emptied with the last mention, none for ontologies | semantic-annotations: Annotation Extraction | core/src/annotations.rs | core tests | 1 | in core already |
| editor-79 | Saving text does not reload the lists | As the feature says | vault-outside-changes | index.rs `apply_changes` | outside-objects | 1 | port |

### F. Caret and scroll

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| editor-80 | Caret and scroll come back | On entering Write or opening another page in Write: focus, caret at the stored line/column, stored scroll offset within 2 px, moved only as far as needed to show the caret line | editor-position-restore | PageEditor:642; cursor-position.ts | cursor-restore | 2 | port |
| editor-81 | Never edited page | Line 2 column 1, scroll 0; a one-line page: end of text. Stored line past the end: end of page, scrolled to the end; column clamped | editor-position-restore | cursor-position.ts | unit tests | 1 | port |
| editor-82 | When it is stored | On leaving Write, page or vault switch, quit, close, and 1 s after an edit; never before the restore finished; pages only viewed get no entry | editor-position-restore | PageEditor:604-709 | cursor-restore | 2 | port |
| editor-83 | Survives a restart | `cursor.toml` in the config dir, per vault id and page; 10 000 entries; entries of missing pages of that vault dropped on a page's first save | editor-position-restore | core/src/cursor_positions.rs | cursor-restore | 1 | in core already |
| editor-84 | Preview starts at the top of a newly opened page | As the feature says | page-crud | PageEditor:264 | none | 1 | port |
| editor-85 | Outline jumps | Jump to heading n: Write puts the caret on it and it at the top; Preview scrolls. The heading at the top is reported back 120 ms after scrolling and held after a jump until the person scrolls. The panel belongs to the right-panel area; the editor offers `jump_to(index)`, live text and `top_heading()` | desktop-outline-panel | PageEditor:711-900; outline.ts | right-panel-tabs (outline) | 2 | port |

### G. Preview

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| editor-86 | GFM | Headings, lists, quotes, rules, tables, strike (`~~x~~` and `~x~`), autolinks for full URLs and `www.` (not `README.md`), hard breaks as in CommonMark. Raw HTML shows nothing | markdown-rendering | markdown/render.ts | preview-rendering; golden.test.ts | 3 | port |
| editor-87 | Shortcodes | `:smile:` shown as emoji; no `:-)` | page-crud | markdown/render.ts | render.test.ts | 1 | port |
| editor-88 | Heading anchors | `[x](#slug)` scrolls; GitHub slugs, repeats get `-1`, `-2` | markdown-rendering | render.ts; wikilink-plugin.ts | render.test.ts | 1 | port |
| editor-89 | Task boxes in Preview | No bullet, box 1.1 em; click on the box or Space on the focused box toggles; saved at once, not after 800 ms | page-task-list-interaction | task-list.ts; PageEditor:525 | preview-rendering | 2 | port |
| editor-90 | Text of a task does not toggle | As the feature says | page-task-list-interaction | wikilink-plugin.ts | preview-rendering | 1 | port |
| editor-91 | The ticked task is the one that changes | Defect in the current code, checked by running it: `toggleTaskListItemAtIndex` counts lines and knows fences only without an info string, so after a ```` ```ts ```` block the wrong task is ticked or none (in quotes and `1)` lists the count differs too). Port by source offset of the box, not by index | page-task-list-interaction | task-list.ts:3 `isFence` | none (add one: task after a ts block) | 1 | port, fixed |
| editor-92 | View stays put on a re-render | After a tick or a list change the block at the top keeps its offset (3 px at most); an unchanged result redraws nothing | markdown-rendering | PageEditor:343-416 | page-preview | 2 | port |
| editor-93 | Wikilinks | Resolved ones open the page or memory with that exact title. Spec slug-resolution says case-insensitive; code compares exactly in both modes (see question 3) | slug-resolution; cerbo-link-resolution | cerbo-rules.ts:142; page-like.ts | preview-rendering, object-tree-memory-links | 1 | skip: `[[Title]]` is not a link (decision of the user) |
| editor-94 | Broken wikilink creates the page | Click makes a page with that title at the root and opens it in Write | wikilink-editing | stores:2124 `createPage` | none (add one) | 1 | skip: `[[Title]]` is not a link (decision of the user) |
| editor-95 | Cerbo links open by kind | Page/memory: editor. Database, canvas, image, PDF: viewer. Other attachment: system application. View: sidebar. Missing: toast `Nothing in this vault has the id <uuid>.` | cerbo-link-resolution | stores:1518 `openCerboObject` | preview-rendering, typing-latency | 2 | port |
| editor-96 | Link into another vault | Toast "Links to other vaults cannot be opened yet." | cerbo-link-resolution | PageEditor:460 | none | 1 | port |
| editor-97 | Old link forms | `cerbo://<uuid>`, `cerbo://objects/<uuid>`: a click does nothing | cerbo-link-resolution | cerbo-uri.ts | unit tests | 1 | port |
| editor-98 | External links | http, https, mailto, tel, tg open in the system handler on a plain click; other schemes do nothing | external-links | link-guard.ts | none for tg (add one with a fake handler) | 1 | port |
| editor-99 | Link address popover | On hover or keyboard focus, whole app: address as written, 6 px below the link, above without room, 8 px from the window edge; hidden on leave, blur, scroll, press, Escape; none for empty or `#`. Takes no pointer events | external-links: Link address popover | link-preview.ts | link-preview unit tests | 2 | port |
| editor-100 | Navigation guard | Nothing may load in place of the app | external-links: allowed by the desktop shell | src-tauri/src/navigation.rs | editor-links | 1 | skip: webview specific. Keep the scheme list for the opener |
| editor-101 | Mentions | As editor-54, but unresolved is red wavy; escaped `\[Not]{schema:Place}` stays text; a mention is never a link | semantic-annotations | cerbo-rules.ts:151 | preview-rendering | 1 | port |
| editor-102 | Images | Attachment, https and legacy `assets/`; `![[x.png]]` stays plain text. Scaled down to the page width | page-attachments: Embed image attachment | cerbo-images.ts | attachment-drop | 2 | port |
| editor-103 | Not downloaded attachments | Dashed box in place of the image, dotted muted link; turns into the image after the next sync without reopening | vault-git-lfs | cerbo-images.ts | vault-git-lfs-offline | 2 | port |
| editor-104 | Legacy file links | `![[file.pdf]]` as a paperclip link, `assets/<file>` links. Opening is broken today: the command gets the page's uuid and answers "Not an attachment: <uuid>" | none | PageEditor:454 | none | 1 | skip opening: dead path of the old layout; show the text |
| editor-105 | Click on a picture or diagram opens the zoom viewer | Not when linked, not after a selection drag, not for a broken diagram | visual-zoom | zoom/zoomable.ts | mermaid-preview | 2 | port (viewer in the viewers area) |
| editor-106 | Wide tables scroll in their own box | Shadow on each edge that hides something; keyboard reachable | markdown-rendering | markdown-tables.ts | markdown-tables | 2 | port |
| editor-107 | Click or Enter on a header sorts | Ascending, then descending; numbers by value (sign, currency, percent, both decimal styles), text in natural order, empty cells last ascending; only the view changes, a re-render restores the source order | markdown-rendering | markdown-tables.ts `compareCells` | markdown-tables | 2 | port |
| editor-108 | Code colours come lazily | Within 1 s of scrolling to a block; far blocks are not coloured; follows the theme | page-open-performance; markdown-rendering | markdown/lazy-highlight.ts, highlight.ts | lazy-code-highlight | 2 | port |
| editor-109 | Mermaid diagrams | Drawn from ```` ```mermaid ````, light/dark theme, 200 cached; a broken one shows `Mermaid: <error>` above its source | markdown-rendering | mermaid-plugin.ts | mermaid-preview | 3 | port (see question 6) |
| editor-110 | Large page opens fast | 137 KB: text within 300 ms, no main-thread block over 200 ms in 3 s, leaving blocks under 100 ms | page-open-performance | PageEditor:336-404 | page-switch-timing | 3 | port |
| editor-111 | Image of an object the list does not know | Reload the object list once after 150 ms; each uuid asks once per open page; then drawn | page-attachments | object-refresh.ts | unit tests | 1 | port |
| editor-112 | Text can be selected and copied in Preview | Across blocks; the agent panel quotes it (`data-quote-source="page"`) | agent area | PageEditor markup | agent area | 2 | port |

### H. Outside changes

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| editor-113 | Unedited page follows the file | In either mode, no question, nothing written back. Spec asks in edit mode always; code asks only with unsaved edits (agreed in e2e) | current-page-filesystem-sync | page-sync.ts `decideExternalPageChange` | external-change | 2 | port as code |
| editor-114 | Events without news are ignored | File equals the buffer: becomes the saved text. File equals the last own write: ignored, waiting save resumed. By content, not by counting events | current-page-filesystem-sync: Ignore unchanged | page-sync.ts; PageEditor:188-197 | external-change | 2 | port |
| editor-115 | A waiting save cannot overwrite the outside change | The pending autosave is cancelled before the file is read | same | PageEditor:178-185 | external-change | 2 | port |
| editor-116 | Conflict dialog | Buttons Preview diff, Load changes, Overwrite. Editor text untouched until chosen. Later events for the same page while open are ignored | current-page-filesystem-sync: Edit mode conflict choice | ExternalChangeDialog.svelte | external-change | 2 | port |
| editor-117 | Load changes | Reads the file now, replaces the text (not undoable), writes nothing | same | PageEditor `loadCurrentPageFromDisk` | external-change | 1 | port |
| editor-118 | Overwrite | Writes the draft; its own event does not ask again. Set the saved text here (today only the watcher event clears the dot) | same | PageEditor `overwriteCurrentPage` | external-change | 1 | port |
| editor-119 | Escape and a click outside mean Overwrite | Tested behaviour, though it destroys the outside change (see question 5) | none | ExternalChangeDialog.svelte | external-change | 1 | port |
| editor-120 | Keys of the dialog | Arrows cycle, Enter runs the marked button, `p` previews. Defect: in the diff view Enter on the marked "Overwrite" loads, and on "Load changes" does nothing; GTK focus handling fixes it | none | ExternalChangeDialog.svelte | none | 1 | port, fixed |
| editor-121 | Diff on demand | Reads the file at that moment; unified, draft as old, file as new; Preview diff disappears, the two choices stay; no refresh control; opaque | fs-change-diff-preview | page-sync.ts `loadPageDiffFile` | external-change | 2 | port |
| editor-122 | Objects changed outside | New, renamed or removed objects update tree, links, pickers without reopening the vault | vault-outside-changes | index.rs; stores:1362 | outside-objects | 2 | port (watcher shared with the vault area) |

### I. Attachments

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| editor-123 | Drop files on the editor | Write mode, over the text only. Each file copied into its own Attachment, in the page's folder; reference at the drop point: `![name](cerbo:///uuid)` for png jpg jpeg gif webp svg bmp, else `[name](...)`; `\ [ ]` escaped | editor-attachment-drop; page-attachments | editor-attachments.ts; attachment-drop.ts | attachment-drop | 2 | port |
| editor-124 | Several files | Stored in order, references joined by newlines, one undo step | editor-attachment-drop | `storeAndInsert` | unit tests | 1 | port |
| editor-125 | Drop position | At the pointer, not the caret; off the text: at the caret | same | `viewHitTest` | attachment-drop | 1 | port |
| editor-126 | Drop feedback | Dashed outline and tint over the editor, 2 px line at the insertion place; gone on leave | same | PageEditor CSS; `showIndicatorAt` | none | 1 | port |
| editor-127 | Drop a web link or web image | Downloaded (http/https, 256 MiB, 300 s); named by the URL's last segment plus the type's extension, else `dropped-YYYYMMDD-HHMMSS` | same | page.rs `attachment_fetch`; core/src/http.rs | page.rs tests | 1 | port |
| editor-128 | Drop image data, HTML or text from another application | Bytes stored as a file: image by type, `.html`, `.txt`, name `dropped-<stamp>.<ext>` | same | `pendingFromContent`, `classifyDrop` | attachment-drop | 2 | port |
| editor-129 | Drags inside Cerbo are not stored | Moving a text selection keeps working as an ordinary move | same | `internalDrag` | none | 1 | port |
| editor-130 | Paste an image | `pasted-<stamp>.png` (or the file's name) replaces the selection | same | `classifyPaste` | attachment-drop | 1 | port |
| editor-131 | Paste files copied in a file manager | Checked before images, images before text | same | `classifyPaste`; page.rs `clipboard_file_paths` | none (xclip in the shell) | 1 | port |
| editor-132 | Plain text pastes as text | Also rich text with a plain variant; a bare path list becomes attachments only if the clipboard really holds files | same | `looksLikeCopiedPaths` | unit tests | 1 | port |
| editor-133 | Typing while a file is stored | The insertion place moves with edits; if an edit touched it, the caret is used | same | `rebaseRange` | unit tests | 1 | port (a GtkTextMark does it) |
| editor-134 | Page changed meanwhile | Nothing inserted; toast `Stored N attachment(s), but the page changed before they could be linked` | same | `storeAndInsert` | unit tests | 1 | port |
| editor-135 | Failed copy | Toast `Could not attach <name>: <error>`; no reference, no partial object; others still inserted | same; page-attachments: A failed copy leaves nothing behind | `storeAndInsert` | attachment-drop | 1 | port |
| editor-136 | Attachments panel lists the page's attachments | Linked attachments once each in order of appearance; loads only while visible; refreshed after the save that added one | page-attachments: List | AttachmentsPanel.svelte; stores:2379 | attachment-drop, right-panel-tabs | 2 | port |
| editor-137 | Row click copies the reference | The same markdown as a drop inserts | none | AttachmentsPanel `copyLink` | none (add one) | 1 | port |
| editor-138 | Open with the system application | Disabled when not downloaded | page-attachments | page.rs `attachment_open` | none | 1 | port |
| editor-139 | Delete an attachment | Dialog; goes to the trash; links stay and break; the page stays open | page-attachments: Delete | AttachmentsPanel `deleteAttachment` | attachment-drop | 1 | port |

### J. Links from outside

| id | feature | exact behaviour | spec requirement | source | e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| editor-140 | `cerbo:` links from other applications | A second launch with a link hands it to the running window, which saves, switches vault if needed and opens it. Unregistered vault: toast `The link points to a vault that is not registered here (<id>).` | os-link-handler | src-tauri/src/link_handler.rs; stores:1554-1600 | system-link | 2 | port (window/lifecycle area owns the hand-over) |
| editor-141 | Link that names no object | Toast `Cerbo cannot open the link <href>: it names no object of a vault.` | os-link-handler | system-link.ts | system-link | 1 | port |

141 features, 3 of them skipped; total weight 210.

## 2. Backend

In the relm4 app there is no IPC: call `cerbo_core` directly from a worker
thread. Core calls block (files, index lock), so none runs on the GTK thread.

### 2.1 Context rules that live in src-tauri

- Global context: `CerboContext { config_dir, cache_dir }` of the user (`src-tauri/src/lib.rs` `get_context`). Used for cursor positions, vault list, settings.
- Vault context: the same struct with `config_dir` = the vault root (`get_vault_ctx`). Used for every page and object call. Error without a vault: `No vault is open`.
- Temporary objects: `ctx_for(app, uuid)` (`src-tauri/src/temporary.rs:18`, about 20 lines) returns the temporary store's context when it holds the uuid, else the vault's: `vault_identity::read(&vault.config_dir)` gives the id, `temporary::root(&cache_dir, &id)` the store, `temporary::holds(&temp, uuid)` the test. Used by read, write and title update only.
- Every mutation runs as `cerbo_core::guide::collecting_warnings(work)` on a blocking thread; the warnings go to the window (`guide-warning`, a list of strings) (`lib.rs` `off_main_reporting`).
- Mutations are serialised by the frontend (`write-queue.ts`, `vaultWrite`). In the port: one worker thread with a FIFO channel per open vault.

### 2.2 Commands

| Tauri command | Arguments -> result | Behind it | Extra logic to port |
|---|---|---|---|
| `page_create` | title, slug?, virtualPath? -> uuid | `cerbo_core::page::page_create_with_metadata(&ctx, title, slug, virtual_path)` | none |
| `page_read` | uuid -> text | `page::page_read(&ctx, uuid)` | `ctx_for` |
| `page_write` | uuid, content -> content | `page::page_write(&ctx, uuid, content)`; also writes annotations.ttl and the index entry | `ctx_for`; the result is the input, not the stored text |
| `page_update_title` | uuid, newTitle | `page::page_update_title(&ctx, uuid, new_title)` | `ctx_for` |
| `page_delete` | uuid | `page::page_delete` -> `object::object_delete` (rename into `trash/`) | none |
| `page_list` | -> [{uuid, title, virtualPath}] by title, without memories | `page::page_list(&ctx)` | none |
| `object_list` | -> tree entries | `object::object_list(&ctx)` | the frontend drops type `View` |
| `vault_objects_list` | vaultId -> [{uuid, title, objectType, file?, notDownloaded}] | `vault::list_vault_objects(&ctx, &path)` with `vault::get_vault_path` | feeds pickers, link colours, images |
| `vault_update_last_page` | vaultId, uuid | vault area | called on every page open |
| `prefix_map_get` | -> {prefix: namespace} | `prefix_map::PrefixMap::load_vault` plus `resolved_prefixes` (`src-tauri/src/semantic.rs:381`) | built-in prefixes and the vault's own ones merged as in a query |
| `cursor_position_load` | vaultId, uuid -> {line, column, scrollTop}? | `cursor_positions::load_cursor_position(&global, vault, uuid)` | none |
| `cursor_position_save` | vaultId, uuid, line, column, scrollTop? | `cursor_positions::save_cursor_position(&global, vault, uuid, pos, exists)` | the `exists` closure: object folder is there, or the vault is unknown (`page.rs:160`, 6 lines) |
| `attachment_list` | uuid (page) -> [{uuid, title, mime_type, not_downloaded}] | `object::attachment_infos(&ctx, page)` | none |
| `attachment_add` | uuid (page), srcPath -> uuid | `object::attachment_add(&ctx, page, &path)` | none |
| `attachment_upload` | raw bytes; name and page in headers -> uuid | `object::attachment_add_bytes_to_page(&ctx, Some(page), name, &bytes)` | headers fall away |
| `attachment_fetch` | url, fallbackName, pageUuid? -> {uuid, name} | `http::fetch_bytes(url, 256 MiB)`, `http::fetched_file_name(url, type, fallback)`, then as above | the three-step chain (`page.rs:275`, 14 lines) |
| `attachment_delete` | uuid (attachment) | `object::attachment_delete(&ctx, uuid)` | none |
| `attachment_open` | uuid (attachment) | `object::attachment_file_path`, refuse with `object::not_downloaded_error`, then the system opener | use `gtk::FileLauncher` |
| `clipboard_file_paths` | -> [path] | GTK 3 clipboard (`page.rs:319`) | replaced by `gdk::FileList` from `gdk::Clipboard` |
| `temporary_list`, `temporary_gone` | vaultId / uuid | daemon `Call::TemporaryList`; `temporary::was_temporary` | agent area |
| `link_take` | -> href? | `src-tauri/src/link_handler.rs` (161 lines): Unix socket `<cache>/desktop-links.sock` | `gio::Application` with `HANDLES_OPEN` can replace it |

External links open through the opener plugin; in the port `gtk::UriLauncher`, only for `http`, `https`, `mailto`, `tel`, `tg`.

### 2.3 Events

| Event | Payload | Sent by | Use here |
|---|---|---|---|
| `page-file-changed` | vaultId, uuid | `src-tauri/src/index.rs` `page_change_worker`; 200 ms quiet per vault, one per page whose page.md still exists, own writes included | section H of the table |
| `vault-objects-changed` | vaultId | `index.rs`, same 200 ms; only when an object appears, goes, or changes type, title, path, slug, MIME type or page.md presence; also after lost events | reload pages, objects, views, prefixes |
| `semantic-index-ready` | none | index worker | links panel only |
| `guide-warning` | [text] | `off_main_reporting` | toast |
| `temporary_changed` (daemon) | vault, object, change | daemon | re-read the open temporary page when it has no edits |
| `link-open` | none | link handler | take and open the link |

The watcher is Tauri-side code with no core equivalent: `src-tauri/src/index.rs`, 703 lines,
of which the change detection, page events and object events are about 250. The
daemon has a similar one (`cerboid/src/watch.rs`, `Event::PageChanged { vault,
page, change, origin }`), but it reports every file of an object and does not
tell a text save from a rename. Port the module with its `notify` watcher into
the new crate; replace `AppHandle::emit` by a channel into the relm4 component.

### 2.4 Logic that exists only in TypeScript

Pure modules, best ported one to one as Rust modules with their unit tests:

| Module | Lines | What it does |
|---|---|---|
| `link-picker.ts` | 320 | trigger detection, search index, insertion |
| `editor-pickers.ts` | 196 | emoji and mention triggers, open/closed state |
| `attachment-drop.ts` | 310 | classification of drops and pastes, names, references, rebase |
| `live-preview.ts`, `markdown-extensions.ts`, `block-decorations.ts` | 389 | what to hide and style, given the parse and the selection |
| `editor-tables.ts`, `editor-images.ts`, `cerbo-links.ts`, `mentions.ts` | 405 | widgets and link styling |
| `markdown/render.ts`, `cerbo-rules.ts`, `cerbo-images.ts` | 617 | Preview rules on top of markdown-it |
| `page-sync.ts` | 188 | reload / ask / ignore, single-hunk diff |
| `autosave.ts`, `write-queue.ts` | 78 | debounce, order |
| `cursor-position.ts`, `h1-title.ts` | 88 | restore rules |
| `task-list.ts` | 46 | replace, see the defect noted in the table |
| `markdown-format.ts` | 77 | format commands |
| `markdown-tables.ts` | 193 | number parsing and cell order (the DOM part falls away) |
| `outline.ts` | 273 | headings with offsets, jump hold |
| `cerbo-uri.ts`, `page-like.ts`, `object-refresh.ts`, `system-link.ts` | 213 | `cerbo_core::uri::parse_object` covers the first |

Algorithms worth fixing in writing:

- Trigger detection reads the caret's line only: try `\[\[([^\][\n]*)$`, then the `](cerbo://` form, then `\[([^[\]]*)$`. A hit is dropped if it sits in inline code (count backtick runs up to it), on a fence line, or in a fenced block (scan the lines above once, remember the answer for this line). Fence: up to 3 spaces, 3 or more of `` ` `` or `~`; closed by the same character, at least as long, with nothing after it.
- Autosave: `schedule(key, value, dirty)` restarts one 800 ms timer; a different key first flushes the old one; not dirty cancels; `flush()` writes now and waits for a running save; `cancel(key)` returns whether something was waiting.
- Outside change, on `page-file-changed` for the open page: stop if the dialog is open for it; cancel the waiting save; read the file; equal to the buffer: saved text = file, done; equal to the last own write: put the save back, done; buffer unedited: replace; else ask. The own-write map is per vault and page and outlives the editor.
- Diff: common first lines and common last lines are cut off, the rest is one hunk `@@ -start,len +start,len @@`; draft is old, file is new. A real line diff (`similar`) is a fair replacement.
- Caret restore: `line`/`column` are 1-based, columns in UTF-16 units today; GTK counts characters. The difference shows only on lines with characters outside the BMP before the caret; clamp.
- Image extensions: png jpg jpeg gif webp svg bmp. Type to extension: those plus html, txt, pdf.
- Paste order: `x-special/gnome-copied-files`, `text/uri-list` with local files, image data, other files, then text.
- Preview: mermaid cache 200, code cache 500, chunks of 12 000 characters of source, one per frame.

## 3. Strings

| Where | Text |
|---|---|
| New page title | `Untitled` |
| Delete dialog | `Delete note?` / `This will permanently delete "<title>" and all its assets.` / `Delete`, `Deleting…` |
| Rename dialog | `Rename Page`, `Current Title:`, `New Title`, placeholder `Enter new title...`, `↵ to rename`, `esc to close`, `Renaming...` |
| Conflict dialog (e2e) | `External changes detected` / `This page changed on disk. Load the updated version or overwrite it with your current draft.` / `Preview diff`, `Load changes`, `Overwrite` |
| Format toolbar | `Formatting`; `Bold`, `Italic`, `Strikethrough`, `Inline code`, `Link`, `Bulleted list`, `Quote` |
| Link picker (e2e) | `Search objects`, `Link search`, `Suggestions`, `No objects found` |
| Mention tooltip (e2e) | `schema:Place\n<iri>`; `nope:Widget\nUnknown prefix "nope" in this vault` |
| Attachments panel | `Attachments`, `Loading...`, `No attachments for this page.`, `Click to copy markdown link`, `Open with system default app`, `Not downloaded yet: sync to download it`, `Delete attachment`, `not downloaded`, `Its bytes are still on the LFS server; the next sync downloads it` |
| Delete attachment | `Delete attachment?` / `"<name>" will be moved to the vault trash. Links to it in pages stay and stop working.` |
| Not downloaded in a page (e2e: `not downloaded`) | `<name>: not downloaded`; tooltip `Not downloaded: its bytes are still on the LFS server; the next sync downloads it` |
| Opening it (core) | `<title> is not downloaded: its bytes are still on the vault's LFS server; the next sync downloads it` |
| Attach errors (e2e: the file name) | `Could not attach <name>: <error>`; `Stored <n> attachment(s), but the page changed before they could be linked`; `only files and web links can be attached`; `unreadable data URL` |
| Link errors (e2e: `cannot open the link`) | `Links to other vaults cannot be opened yet.`; `Nothing in this vault has the id <uuid>.`; `The link points to a vault that is not registered here (<id>).`; `Cerbo cannot open the link <href>: it names no object of a vault.` |
| Mermaid | `Mermaid: <error>` |
| Empty state | `Select a page from the sidebar, or create a new one.` |
| Error toast | `Dismiss`; hides after 5 s |

Hooks the tests use now: test ids `page-editor-input`, `page-editor-scroller`, `page-preview`, `page-format-toolbar`, `page-editor-<bold|italic|strike|code|link|bullet|quote>`, `floating-mode` (with `data-mode`), `task-box`, `editor-table`, `page-link-picker`, `page-emoji-picker`, `page-mention-picker`, `link-href-popover`, `attachment-not-downloaded`; attributes `data-page`, `data-caret-restored`, `data-cerbo-resolved`, `data-cerbo-uuid`; and `window.__cerboEditor`. Keep the ids as widget names, so that the scenarios keep their wording.

## 4. e2e scenarios to carry over

Fixtures: vault with page `Index` (`ba079793-b2ff-4ca6-ba88-8764ce6668c3`), the 137 KB page (`00000000-0000-4000-8000-000000137137`, `e2e/fixtures/large-page.ts`, exact length matters), image attachment (`e2e/fixtures/attachments.ts`), object tree with a memory (`e2e/fixtures/object-tree.ts`).

`editor/`

- page-crud-editor: Ctrl+N, type the title, page.md has the H1.
- page-crud-editor: typed text reaches page.md by autosave.
- page-crud-editor: Bold button wraps the selection; Ctrl+B unwraps, Ctrl+I makes italic.
- page-crud-editor: Delete from the page menu removes the page file.
- live-preview: heading without hashes away from the caret, with them on the line.
- live-preview: bold and link marks hidden; only the touched element is revealed.
- live-preview: quote, bullet and fences hidden; fences back with the caret in the code.
- caret-hidden-marks: Right into and through a link, offset by offset; out again and it hides.
- caret-hidden-marks: Home and End around a bold word.
- caret-hidden-marks: click after the 4th shown character of a heading gives offset 7; text unchanged.
- markdown-is-text: buffer equals the file for the 137 KB page.
- markdown-is-text: caret walk over link, table, task, code, bold, then leave: bytes and mtime unchanged.
- markdown-is-text: one replaced word is the only change on disk.
- write-mode: text shown, typing keeps the caret, undo and redo.
- write-mode: edit visible in Preview after autosave; `i` and Escape; undo still works after both.
- write-mode: a `ts` block has more than one colour.
- editor-images: picture in place of its line; markdown with the picture below with the caret there.
- editor-tables: grid without pipes; markdown with the caret inside; grid again; click enters it.
- editor-links: click on a web link in a grid leaves the app and the editor as they are.
- cerbo-links: resolved, broken and wiki links by text and state; markdown with the caret inside.
- cerbo-links: Ctrl+click on a broken link does nothing; on a resolved one opens it with the edit saved.
- mentions: styled text, unknown prefix marked, markdown with the caret inside.
- task-boxes: boxes and states; tick changes one character on disk, caret stays; untick; markdown on the line.
- typing-latency: 137 characters into the 137 KB page, none lost across an autosave; timings printed, budget by `CERBO_LATENCY_BUDGET=1`.
- typing-latency: link and emoji picker next to the caret deep in the page; undo of one word.
- typing-latency: small page, no Preview work while typing, Preview shows the text after the switch.
- typing-latency: cerbo link in the large Preview opens its page.
- page-preview: no Preview in Write; j and k scroll; task ticked far down moves the view by 3 px at most. (The `content-visibility` check is webview specific: skip.)
- page-switch-timing: open and leave the 137 KB page in both modes; timings printed, budget by `CERBO_SWITCH_BUDGET=1`.
- lazy-code-highlight: last block coloured within 1 s of scrolling to it, far blocks not before.
- phone-write-mode: scroll to the end of the 137 KB page, caret at the end visible (narrow window only; keyboard part skipped).

`vault/`

- link-picker: opens with the query mirrored, Enter inserts; Tab; click with focus kept; arrows; empty state.
- link-picker: Escape keeps the text and Write, stays closed while typing; `]`; space after `[`.
- link-picker: closed for `- [`, inline code, fenced code; `[[` works; one undo step; near the caret.
- link-picker: emoji offered, inserted, undone; not for a time, a URL or code; Escape.
- link-picker: mention prefixes offered and completed.
- autosave-leave: edit and open another page at once; edit and open another vault at once.
- external-change: ask with unsaved edits; diff; load; overwrite; Escape overwrites.
- external-change: reload without asking in Write and in Preview, nothing written back; undo does not bring a dropped draft back.
- attachment-drop: file; missing file gives a toast and no reference; pasted image, shown in Preview; text fragment as `.txt`.
- attachment-drop: drop at the pointer inside a word, one undo; delete from the panel keeps the page.
- cursor-restore: caret and scroll after another page, after Escape and `i`, after a restart.
- dblclick-edit: text enters Write, a link does not.
- page-view-clean: viewing changes no file; an edit stamps the date.
- preview-rendering: mentions with tooltip, unknown prefix, escaped brackets; tasks shown, ticked, unticked, not by their text; editor text follows.
- preview-rendering: wikilink opens a page, cerbo link comes back.
- markdown-tables: only the wide table scrolls, edge marks follow; sort by header twice, source untouched.
- mermaid-preview: diagram drawn, broken one reported, zoom viewer opens, zooms and closes.
- outside-objects: page made, renamed, removed outside: tree and link follow; saving text reloads no list.
- object-tree-memory-links: memory opens from a cerbo link and a wikilink.
- page-navigation: Ctrl+E both ways; Shift+J while typing is text.
- system-link: second launch with a link opens the page; a link without object shows the toast.
- vault-git-lfs-offline: placeholder while not downloaded, image after the next sync.
- new-page-helpers `createPage`: the shared step (Ctrl+N, title selected, type, wait for the tree row).

New scenarios, for behaviour no e2e covers: list and quote buttons, link button, Enter in lists, inline image, failed save, own-vault link stored as local, edit then window close, broken wikilink creates the page, task after a `ts` block, copy of an attachment reference, files pasted from a file manager, `tg:` link with a fake handler.

## 5. Hard parts in GTK 4

Nothing here has been prototyped. The statements on GTK behaviour come from its
documentation and general knowledge; prototype 5.1 and 5.2 first, because the
rest depends on them.

### 5.1 Hiding marks without changing the text

Use a `sourceview5::Buffer` that holds exactly the file's text, one per page
(8 kept), and `TextTag`s for all styling. Marks get a tag with `invisible`.
Never use child anchors or `insert_paintable` in this buffer: they put U+FFFC
into the text and into the undo history. Tags are not undo steps.

On each `changed` or caret move: parse, work out the touched elements, and
retag only the difference (old touched elements and new ones, plus the edited
blocks). Skip while a preedit string is shown (`preedit-changed`).

Parsing: `pulldown-cmark` 0.13 is in the lock file already and gives byte
ranges (`into_offset_iter`), with tables, tasks and strike. It does not report
the marks themselves, so derive them from the element's range and its children;
wikilinks and mentions stay own rules. Re-parse only from the changed top-level
block to the next stable one; a full parse on idle is the check.

### 5.2 Caret over invisible text

GTK's own cursor movement skips invisible positions, so Right from before a
link would land behind `[`, not on it, and the test expects each offset. Take
over `move-cursor` for characters and line ends: compute the next offset in the
real text, retag so that the place is visible, then place the caret. Leave
words, pages and up/down to GTK, then retag. For a click: let GTK place the
caret from the shown text (`iter_at_location` before retagging), then reveal,
and hold the scroll offset.

### 5.3 Widgets in the text: images, tables, bullets, boxes

- Bullets and boxes: keep the mark in place with a transparent colour and draw over it in `snapshot_layer` of a `sourceview5::View` subclass, at `iter_location`; hit-test clicks on boxes with a capture-phase `GestureClick`.
- Images and grids: hide the source lines and reserve the height with `pixels-below-lines` / `pixels-above-lines` on a neighbouring visible line; show the widget with `TextView::add_overlay` in buffer coordinates and move it after each layout change. A paragraph hidden as a whole has no height of its own, which is why a neighbour carries the space. Case to test: the block is the first or last thing in the page.
- If that proves unstable, the fallback is a source line kept visible in small muted type with the picture below. It loses the "grid without pipes" row, so ask before taking it.

### 5.4 Preview

Recommended: a second, read-only `TextView` with a buffer built from the parse,
not a web view. There, anchors are fine: `Grid` for tables in a horizontal
`ScrolledWindow`, `Picture` for images, `CheckButton` for tasks (each knows its
source offset), tags for text and code. One text view keeps selection across
blocks for copy and quoting. Fill it in pieces on idle to stay within 200 ms.
The agent chat needs the same renderer, so put it in a module of its own.
A tick can patch the one box instead of building the page again, which removes
the scroll anchoring problem.

A `WebView` (webkitgtk 6 is in the dev shell) with the present renderer would
be quicker to finish, but keeps a browser in the app and the slow start of it.

Mermaid has no native library with the same coverage. Render it in one hidden
WebKit view, created on the first diagram, to an SVG and show that as a
texture; SVG text in `foreignObject` needs `htmlLabels: false`.

### 5.5 Code colours

GtkSourceView highlights a whole buffer in one language, so its engine does not
fit fenced blocks. Highlight each block on a worker (`syntect` or tree-sitter)
and apply tags when the block is near the view; keep the results by language,
text and theme. Map to the material-lighter and palenight colours.

### 5.6 Pickers

A `gtk::Popover` with `autohide` off and `can_focus` off, parented to the text
view, pointing at `iter_location` of the trigger. Keys go through a
capture-phase `EventControllerKey` on the view and are stopped only while the
picker is open. Test on Wayland that it never takes the focus. Emoji: the
`emojis` crate has GitHub shortcodes; compare its names with
`markdown-it-emoji` before relying on it.

### 5.7 Undo

`TextBuffer` groups typing by itself; wrap each command in
`begin_user_action` / `end_user_action`. Loading outside text uses
`begin_irreversible_action`, which clears the undo stack in GTK 4, while today
earlier steps survive. The visible promise (Ctrl+Z does not bring the draft
back) holds.

### 5.8 Drop and paste

`DropTarget` for `gdk::FileList`, `gdk::Texture` and `String`; HTML and raw
`image/*` bytes need `DropTargetAsync` with the MIME type. A drag from inside
the app has `Drop::drag()` set; let it pass. The text view has its own drop and
paste handling, so the target must sit in the capture phase and `paste-clipboard`
be overridden. Mark the place with a `TextMark` instead of rebasing offsets.
Prefer original image bytes over a texture, which would re-encode as PNG.

### 5.9 Scroll restore

`TextView` learns line heights lazily, so a stored pixel offset is wrong right
after loading. Scroll to a mark first, then correct after `Adjustment`'s
`upper` settles. Storing `scroll_top` as before keeps `cursor.toml` readable by
both apps.

### 5.10 e2e

`tauri-driver` does not apply. The scenarios need: buffer text and selection,
shown lines (visible text plus kind), caret rectangle, link/mention/task lists
with state, synthetic keys, clicks at a character, drop and paste with given
content, frame times. AT-SPI does not carry most of this. Recommended: a test
socket in the app, compiled in behind a feature or opened only by an
environment variable, offering the functions of `e2e/specs/editor-helpers.ts`.
Real key input should still come from outside for the key and focus scenarios.

## 6. Open questions

1. Page without an H1: spec `page-crud` says the backend adds one, the code does not. Which is right?
2. `](cerbo://`: fix as the spec says, or drop the trigger now that `[` covers it?
3. Wikilinks: case-insensitive as in `slug-resolution`, or exact as in the code? And with two pages of one title?
4. Should the link picker offer temporary objects? A vault page that links to one breaks when it is discarded.
5. Escape and a click outside the conflict dialog overwrite the outside change. Keep, or make them "decide later"?
6. Is a hidden WebKit view acceptable for mermaid, or should the first version show the source as a code block?
7. Is Preview without any web view a requirement, or only preferred?
8. May `cursor.toml` and the other files in the config dir be shared by both apps while they exist side by side?
