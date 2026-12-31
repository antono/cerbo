# Parity: editor

What the old desktop app (Svelte in `src/`, Tauri in `src-tauri/`) does around the page editor, and what `cerbruno` has to do to match it. Linux desktop only.

**Specs covered**: `cerbo-link-autocomplete`, `cerbo-link-resolution`, `wikilink-autocomplete`, `wikilink-editing`, `wikilink-to-cerbo-link-insertion`, `page-task-list-interaction`, `semantic-annotations`, `page-attachments`, `preview-scroll-hotkeys`, `visual-zoom`, `current-page-filesystem-sync`, `fs-change-diff-preview`, `vault-outside-changes`, `slug-resolution`, and the delta specs of the active changes `improve-editor-experience` and `replace-carta-editor` (their code exists).

**Changed since (2026-12-31)**: only `[Text](cerbo:///<uuid>)` is an internal link. `[[Title]]` and `![[file]]` are plain text in `cerbruno`, and `[[` opens no picker. What the entries below say about them describes the old app; it holds for `cerbo:` links only (editor-02, 07, 14, 18, 20, 25, 29, 31, 37). editor-33 and editor-34 are left out, see section 9 of `design.md`.

**Neighbour, already built**: `native-desktop-ui` (live preview, text never rewritten, safe saving) describes `cerbruno` itself. It stays in force. Where its wording is narrower than this list (reveal by line, images as text), the change has to modify it.

**How to read an entry**

- *Scope*: **UI** = `cerbruno` must build it. **SHARED** = `core` already does it, `cerbruno` calls it and must not break it. **OUT** = not ported, with the reason.
- *Now*: what `cerbruno` does today, when it does anything.
- *Old app gap*: where the old app itself does not meet its spec.
- *Tests*: the existing WebDriver e2e file under `e2e/specs/` and its cases. They do not run against `cerbruno`; they are the list of cases to repeat.
- Paths without a folder are in `src/lib/`.
- *Rune*: what the pinned revision offers, read from its source and doc comments. Nothing here was built or run.

**Tally**: 83 requirements: 76 UI, 6 SHARED, 1 OUT. Two of the UI ones are built in other areas (editor-79 vault, editor-80 agent). editor-83 stands next to editor-46, where it belongs.

## Terms shared by the entries

- **Write mode** (edit) and **reading mode** (the old app calls it Preview). One flag for the whole app, `app.editorTab` (`stores.svelte.ts:276`), default **reading**. Opening another page keeps the mode; a page just created opens in Write.
- **Touching**: a selection or caret touches a range when they share at least a boundary. A caret just before or just after a link touches it.
- **Object index**: the objects of the open vault: uuid, title, type, virtual path, file, downloaded or not. **Prefix map**: annotation prefix to namespace, for the open vault.

---

## A. Write mode

### editor-01 Markdown is the edited text
- Spec: `live-preview-editing` / Markdown is the edited text. Scope: **UI**
- The document held by the editor is `page.md` byte for byte. Opening, moving the caret, changing mode and leaving write nothing. Changing one word changes only that word on disk.
- Now: done (`cerbruno/src/preview.rs` only computes ranges over the text; `vault.rs` saves the text as is).
- Backend: `core/src/page.rs:33` `page_read`, `:43` `page_write`.
- Tests: `editor/markdown-is-text` (holds the markdown file text as the document; walks the caret through the page and nothing is saved; changing one word changes only that word); `vault/page-view-clean` (leaves its files unchanged; still saves an edit and stamps dateModified).

### editor-02 Syntax hidden away from the caret
- Spec: `live-preview-editing` / Syntax hidden away from the caret. Scope: **UI**
- **Inline elements** show their marks only while the selection touches *that element*: emphasis, strong, strikethrough, inline code, link with a URL, wikilink, mention. Two links on one line reveal separately.
- **Block elements** show their marks while the selection touches the *block*: ATX heading, the whole quote, the whole fenced block, the line of a list item.
- Hidden with the mark: the one space after `#` and `>`. An unordered bullet is drawn `•`; ordered numbers stay. `[text]` without a URL is left alone.
- Looks: headings 1.6 / 1.4 / 1.2 em, bold; levels 4 to 6 body size, bold. Quote: 3 px left border, muted text. Fenced code: tinted background, monospaced, fence lines collapsed to 0.6 em. Inline code: tinted.
- During IME composition nothing is revealed or hidden.
- Now: partly. `preview.rs` reveals per **line**, not per element or block. This is the largest visible difference in Write mode.
- Port from: `live-preview.ts:101-239` (`computeLivePreview`).
- Tests: `editor/live-preview` (heading without its hashes; hashes with the caret on the heading line; hides emphasis marks and link syntax and reveals only the touched element; hides the quote mark, shows a bullet, hides the code fences; shows the fence lines with the caret inside the block).

### editor-03 Caret moves over hidden marks
- Spec: `live-preview-editing` / Caret moves over hidden marks. Scope: **UI**
- Left/Right step over a hidden range as one position, and entering an element reveals it. Home and End go to the visible start and end of the line. A click on the fourth visible character of a heading puts the caret before that character, not three bytes off.
- Rune: `El::conceal` documents that caret motion and hit-testing step over hidden ranges, and copy, find and undo use the full text.
- Tests: `editor/caret-hidden-marks` (walks into a link; walks out of the link on the right; Home and End; a click on the fourth character of a heading).

### editor-04 Unified Editor Interface: two modes
- Spec: `page-crud` (delta of `replace-carta-editor`) / Unified Editor Interface. Scope: **UI**
- **Switching**

| From | Input | Result |
|---|---|---|
| Reading | `i`, `Ctrl+I`, `Ctrl+E`, double click on the page | Write, editor focused |
| Write | `Esc` (not while a picker is open: it closes the picker), `Ctrl+E` | Reading |
| Both | round button at the bottom right of the page | the other mode |

- The button is labelled "Switch to preview" (eye) in Write and "Switch to edit" (pencil) in reading. The same action is in the actions list.
- Double click does not switch when it lands on a link, button, input or table header. `i` does nothing while an input is focused or a dialog or search is open.
- **Format toolbar**, Write only, accessible name "Formatting", in this order: Bold, Italic, Strikethrough, Inline code, Link, Bulleted list, Quote. Marks: `**`, `*`, `~~`, `` ` ``; the last two add or remove `- ` and `> ` on every line the selection touches. Pressing again removes the mark. Link makes `[selection]()` with the caret between the parentheses. Each press is one undo step.
- Keys in Write: `Ctrl+B` bold, `Ctrl+I` italic, `Tab` / `Shift+Tab` indent, `Enter` continues a list or quote, `Ctrl+Z` / `Ctrl+Shift+Z`.
- **Saving**: 800 ms after the last edit (`PageEditor.svelte:66`; `cerbruno` uses 600 ms, either is fine). A page that was not edited is never written. Leaving the page, the vault or the app saves first; closing waits at most 3 s (`cerbruno`: 5 s). A dot by the title marks unsaved text.
- **Title follows the first `# ` line**: after a save, if the first line starting with `# ` differs from the object's title, the title is updated (`persistPage`, `PageEditor.svelte:275`; `extractTitle`, `stores.svelte.ts:2210`). `cerbruno` does not do this today.
- A new page opens in Write with the text of its `# Title` line selected (`h1-title.ts:2`).
- **Undo history** is kept per page for the last 8 pages and survives a change of mode.
- *Old app gap*: the spec asks for a "file attachment picker". There is none; files come in by drop and paste only (editor-47 to 50).
- Backend: `core/src/page.rs:17` `page_create`, `:43` `page_write`, `:58` `page_update_title`. Port `autosave.ts` (63 lines), `markdown-format.ts` (77), `h1-title.ts`.
- Tests: `editor/write-mode` (shows the page text; types at the caret; undoes with Ctrl+Z; autosaves; comes back with i and leaves with Escape; keeps the undo history across Esc and i; colours a fenced ts block); `editor/page-crud-editor` (creates a page and writes its title; autosaves typed text; formats with the Bold button; formats with Ctrl+B and Ctrl+I; deletes the page from the ⋯ menu); `vault/dblclick-edit` (enters write mode on text; leaves a link alone); `vault/page-navigation` (toggles edit and preview with Ctrl+E); `vault/autosave-leave` (keeps an edit when another page or vault is opened at once).

### editor-05 Task boxes toggle from the editor
- Spec: `live-preview-editing` / Task boxes toggle from the editor. Scope: **UI**
- `- [ ]` and `- [x]` are drawn as a checkbox that replaces the bullet and the brackets, unless the caret is on that line. A click flips one character between the brackets, is one undo step, saves like any edit, and does **not** move the caret or reveal the line.
- Now: ☐ and ☑ are drawn; a click only places the caret.
- Port from: `live-preview.ts:63-69` `toggleTask`.
- Rune: `replace_ranges` draws the box as one atomic unit. `on_input_press` gets each press with the modifiers and the text offset under the pointer (`glyph_offset()`) before the caret moves, and returning `true` consumes it. That covers this entry and `Ctrl`+click on links. How the offset maps on a replaced range is to be tried.
- Tests: `editor/task-boxes` (shows checkboxes instead of the marks; ticks a task: one character changes on disk and the caret stays; unticks it again; shows the markdown with the caret on the task line).

### editor-06 Code blocks highlighted in place
- Spec: `live-preview-editing` / Code blocks highlighted in place. Scope: **UI**
- A fence with a known language is coloured in Write, also with the caret in it. An unknown or missing language stays plain. The colours change with the theme.
- Colours, light / dark: keyword `#7c4dff` / `#c792ea`, string `#91b859` / `#c3e88d`, number `#f76d47` / `#f78c6c`, function `#6182b8` / `#82aaff`, type `#b17d00` / `#ffcb6b`, property `#e53935` / `#f07178`, operator `#39adb5` / `#89ddff` (`markdown-editor-state.ts:23-55`).
- Now: monospaced, no colours.
- Rune: `rune-highlights` has an incremental session per document (190 languages).
- Tests: `editor/write-mode` (colours a fenced ts block in more than one colour).

### editor-07 Cerbo links shown by their target
- Spec: `live-preview-editing` / Cerbo links shown by their target. Scope: **UI**
- `[Text](cerbo:///<uuid>)` shows `Text`; `[[Title]]` shows `Title`. Resolved: primary colour, underlined. Broken (no such object or title): `#dc2626`, dashed underline. Redrawn when objects, titles or prefixes change, without a keystroke.
- A link to another vault is not styled as a Cerbo link here; it looks like an ordinary link.
- Now: links are shown by their text with one look; no broken state; `[[Title]]` stays plain text.
- Port from: `cerbo-links.ts:42-104`. Backend: `core/src/uri.rs:79` `object_uuid_in`, `core/src/object.rs:822` `object_list`.
- Tests: `editor/cerbo-links` (existing object as its text, resolved; unknown object as broken; wikilinks by their title, resolved or broken; whole link markdown with the caret in it).

### editor-08 Images shown inline
- Spec: `live-preview-editing` / Images shown inline. Scope: **UI**
- Image alone on its line, caret elsewhere: the picture stands in place of the line. Caret on the line, or image amid other text: the Markdown stays and the picture is shown below the line. While a non-empty selection touches the line, no picture.
- Size: at most the width of the text and 28 em high, proportions kept.
- Sources: `cerbo:` objects of this vault, `assets/<file>`, `https://`. `http://` is not loaded in Write.
- Not downloaded yet (Git LFS): the text `<alt or title>: not downloaded`, tooltip "Not downloaded: its bytes are still on the LFS server; the next sync downloads it". It becomes the picture by itself after a sync.
- An unknown uuid makes the app reload the object list once per uuid, 150 ms later, in case it was just created (`object-refresh.ts:10`).
- Now: dimmed Markdown.
- Backend: `core/src/object.rs:1162` `attachment_file_path`, `:1192` `attachment_not_downloaded`; `core/src/http.rs:28` `fetch_bytes` for web pictures. Port `editor-images.ts` (123 lines) and `markdown/cerbo-images.ts:63-167`.
- Rune: `line_widget_auto(at, child)` puts an element **below** a line of a text field, measured to the field's width, without changing the text. Replacing the line means hiding its text as well; whether a fully hidden line still takes a row of height is to be tried.
- Tests: `editor/editor-images` (shows the attachment image in place of its line; shows the markdown with the picture below it); `vault/vault-git-lfs-offline` (shows as not downloaded; is downloaded by the next successful sync).

### editor-09 Tables readable while editing
- Spec: `live-preview-editing` / Tables readable while editing. Scope: **UI**
- Caret outside: a grid with a header row and no pipes, inline formatting and links inside cells drawn. Selection touching the table: its Markdown. A click on the grid puts the caret at the start of the table. No sorting in Write.
- Links in the drawn grid: `Ctrl`+click or middle click follows them; a plain click places the caret.
- Now: monospaced text with pipes.
- Port from: `editor-tables.ts` (75 lines). Rune: `line_widget_auto` names Markdown tables as its use; the same question as in editor-08 about hiding the source lines.
- Tests: `editor/editor-tables` (shows a grid without pipes; shows the markdown once the caret enters; draws the grid again when the caret leaves; moves the caret into the table when the grid is clicked).

### editor-10 Same editor for every page size
- Spec: `live-preview-editing` / Same editor for every page size. Scope: **UI**
- No plain-text fallback for large pages. On the 137 KB page live preview, pickers and undo work as on a small one.
- Tests: `editor/typing-latency` (keeps pickers and undo on the large page).

### editor-11 Remember the last position per page
- Spec: `editor-position-restore` / Remember the last position per page. Scope: **UI**
- Stored per vault and page: line and column (from 1) and the scroll offset. Written when leaving Write, opening another page, switching vaults, closing the app, and 1 s after the last edit. A page only read stores nothing.
- Backend: `core/src/cursor_positions.rs:75` `load`, `:87` `save` (`cursor.toml` in the config folder, at most 10,000 entries). The caller passes a "does this page exist" check; the one-call helper is only in `src-tauri/src/page.rs:160-165`. The offset-to-line conversion is `cursor-position.ts:20`.
- The scroll offset is in pixels of the old layout. In `cerbruno` it will not match a value stored by the old app; the "keep the caret visible" rule of editor-12 covers it.
- Tests: `vault/cursor-restore` (edits Index, scrolled down).

### editor-12 Restore the position on entering the editor
- Spec: `editor-position-restore` / Restore the position on entering the editor. Scope: **UI**
- Entering Write puts the caret at the stored line and column (column cut to the line's length), restores the scroll, then scrolls further if the caret would be out of view. Works after a restart.
- Now: caret at 0 on every open.
- Port from: `cursor-position.ts:35` `restoreCursorPosition`, `:78` `scrollTopShowingCaret`.
- Tests: `vault/cursor-restore` (after visiting another page; after leaving write mode with Esc; after an app restart).

### editor-13 Fallback when the stored position is unusable
- Spec: `editor-position-restore` / Fallback when the stored position is unusable. Scope: **UI**
- Nothing stored: start of line 2. Page with one line: its end. Stored line past the end: end of the page, scrolled there.
- Port from: `cursor-position.ts:35-65`. Tests: no e2e; unit tests of `cursor-position.ts`.

---

## B. Pickers while typing

One popup serves links, emoji and mention prefixes. Common rules:

- Opens only from typing, never from moving the caret. Placed below the trigger, above it when there is no room, 8 px from the window edges. 240 to 420 px wide, list up to 240 px high.
- The caret stays in the text; the popup never takes focus. For links it has a read-only field at the top that mirrors the typed text, placeholder "Search objects".
- `Up` / `Down` move and wrap; `Enter` or `Tab` accept; `Esc` closes, and it stays closed for that trigger; a click accepts and typing goes on. Closes 150 ms after the editor loses focus.
- Accepting is one undo step and does not open the popup again.

### editor-14 Single bracket opens the link picker
- Spec: `cerbo-link-autocomplete` (delta of `improve-editor-experience`) / Single bracket opens the link picker. Scope: **UI**
- `[` opens the picker with the first objects; `[[` too. **Not** after `![`, an escaped `\[`, in inline code or a fenced block, right after a list marker (`- `, `* `, `+ `, `1. `, also inside a quote: that is a task box), or inside the text of a complete link. `[` followed by a space does not open it.
- Port from: `link-picker.ts:82-228` (`inFencedLines`, `detectTriggerIn`, `inInlineCode`).
- Tests: `vault/link-picker` (opens with a search field and inserts on Enter; does not open for a task-list checkbox or in code; keeps the [[ trigger; opens next to the caret).

### editor-15 Instant search in the link picker
- Spec: `cerbo-link-autocomplete` (delta) / Instant search in the link picker. Scope: **UI**
- Text after the bracket filters on every key, ignoring case, over title, type and virtual path. Titles that **start** with the text come first, then other matches, each group by lowercase title. At most 50 rows. No match: "No objects found".
- Port from: `link-picker.ts:258-310` (`buildLinkIndex`, `searchLinkIndex`). The index is built when the object list changes, not on a keystroke.
- Tests: `vault/link-picker` (shows the empty state for no matches).

### editor-16 Picker selection and dismissal
- Spec: `cerbo-link-autocomplete` (delta) / Picker selection and dismissal. Scope: **UI**
- The common rules above, plus: `]` or a space typed right after `[` closes the picker and leaves the text.
- Port from: `link-picker.ts:312-320`, `EditorPickers.svelte`.
- Tests: `vault/link-picker` (inserts on Tab; inserts on click; moves the selection; dismisses with Escape; dismisses with ] and with a space; inserts as one undo step).

### editor-17 Autocomplete displays path information
- Spec: `wikilink-autocomplete` / Autocomplete displays path information. Scope: **UI**
- Objects of **every** type. Row: `[Type] Title`, then the virtual path in secondary text. Hover: `path/Title`, or the uuid when there is no path.
- Backend: `core/src/object.rs:822` `object_list` (`ObjectEntry` at `:805`). Tests: `vault/link-picker` (opens with a search field…).

### editor-18 Integration with the cerbo:// format
- Spec: `wikilink-autocomplete` / Integration with new cerbo:// format. Scope: **UI**
- Choosing from `[[` replaces the whole trigger with `[Title](cerbo:///<uuid>)`, never `[[Title]]`. Old `[[…]]` links still work. Converting them on save is optional in the spec and not done; do not add it.
- Tests: `vault/link-picker` (keeps the [[ trigger).

### editor-19 Autocomplete produces cerbo:// link format
- Spec: `wikilink-to-cerbo-link-insertion` / Autocomplete produces cerbo:// link format. Scope: **UI**
- The text is the object's current title, with `[`, `]` and `\` escaped. Caret after `)`. Deleted objects are not offered.
- Port from: `link-picker.ts:230` `insertionFor`. Tests: `vault/link-picker` (…inserts on Enter).

### editor-20 Wikilink autocomplete shows no uuids
- Spec: `wikilink-to-cerbo-link-insertion` / Wikilink autocomplete. Scope: **UI**
- No uuid as text in the list; objects with the same title are told apart by type and path. Tests: `vault/link-picker`.

### editor-21 Cerbo URL scheme autocomplete
- Spec: `cerbo-link-autocomplete` / Cerbo URL scheme autocomplete. Scope: **UI**
- Typing `[Some text](cerbo://` opens the same list. Choosing replaces only the URL and keeps the text in the brackets. Text after the scheme filters by title, type or path.
- *Old app gap*: the pattern in `link-picker.ts` ends with `\)$`, so by the code it matches only once the closing `)` stands before the caret. Typing `[Some text](cerbo://` alone does not open the list. `CERBO_LINK`, `link-picker.ts:52`. Read from the code, not tried. `cerbruno` should follow the spec: open as soon as `](cerbo://` or `](cerbo:///` is typed.
- *Old app gap*: the spec wants the full URL visible or on hover; the old app shows the uuid on hover only when there is no path. The two specs agree if the hover shows `cerbo:///<uuid>` for this trigger.
- Tests: none. A new case is needed.

### editor-22 Cerbo URL format correctness
- Spec: `cerbo-link-autocomplete` / Cerbo URL format correctness. Scope: **UI**
- Exactly `cerbo:///<uuid>`, lowercase, no suffix. A hand-typed link with an unknown uuid is kept and drawn broken.
- Backend: `core/src/uri.rs:38` `local`. Tests: `vault/link-picker`; `editor/cerbo-links` (styles a link to an unknown object as broken).

### editor-23 Link autocomplete
- Spec: `wikilink-editing` / Link autocomplete. Scope: **UI**
- Sums up editor-14 to 21. Adds: a page created in this session is offered at once, a trashed one no longer. Depends on the object index following the app's own changes and outside ones (editor-60).
- Tests: `vault/link-picker`; no case for a page just created or trashed.

### editor-24 Editor inserts the vault-relative form
- Spec: `cerbo-link-resolution` / Editor inserts the vault-relative form. Scope: **UI**
- Pickers and attachments insert `cerbo:///<uuid>`, never the form with a vault id.
- Backend: `core/src/uri.rs:38`. Tests: `vault/link-picker`, `vault/attachment-drop`.

---

## C. Following links

### editor-25 Link navigation
- Spec: `wikilink-editing` / Link navigation. Scope: **UI**

| Link | Click in reading mode | Ctrl+click in Write |
|---|---|---|
| resolved `cerbo:` or `[[Title]]` | opens the object | saves the page, then opens it |
| `cerbo:` with an unknown uuid | message, stays | nothing |
| `[[Title]]` with no such page | **creates a page with that title at once** and opens it in Write | nothing |
| other vault | "Links to other vaults cannot be opened yet." | nothing |
| `http`, `https`, `mailto`, `tel`, `tg` | system application | nothing (see below) |
| `#heading` | scrolls to the heading | nothing |
| anything else | nothing | nothing |

- A plain click in Write only places the caret.
- *Old app gap*: `Ctrl`+click on an ordinary web link in Write does nothing, except inside a drawn table. No spec asks for it; opening it in the browser is the natural thing in `cerbruno`.
- Port from: `wikilink-plugin.ts:55-127`, `cerbo-links.ts:106`, `link-guard.ts:17`.
- Rune: `Tx::open_url` for the system application; `on_link_tx` in the Markdown widget; `on_input_press` for the text field.
- Tests: `editor/cerbo-links` (does not open a broken link; opens a resolved link on Ctrl-click, saving the edited page first); `vault/preview-rendering` (phone suite: opens a page from a wikilink and comes back by a cerbo link). None for a broken wikilink creating a page, another vault, or an unknown uuid.

### editor-26 Cerbo URL rendering and click handling
- Spec: `cerbo-link-resolution` / Cerbo URL rendering and click handling. Scope: **UI**
- Both `cerbo:///<uuid>` and `cerbo://<this vault>/<uuid>` are links of this vault. Unknown uuid: "Nothing in this vault has the id <uuid>.", or a text saying the object was temporary and is gone when that is the case. The page stays open.
- Opening by kind (`cerbo-open.ts:28-41`, first match wins): page → editor; object with a viewer → viewer; Memory → page editor; other attachment → system application; view → sidebar; otherwise missing.
- The parts about "the webview SHALL NOT navigate" have no meaning in a native window; what remains is that an unknown link does nothing.
- Backend: `core/src/uri.rs:61` `parse_object`, `:79` `object_uuid_in`; `core/src/temporary.rs:166` `was_temporary`. The kind decision is only in TypeScript. Refusing to open a file that is not downloaded is only in `src-tauri/src/page.rs:363-383`.
- Tests: `vault/preview-rendering`; `editor/editor-links` (keep the app in its window on the desktop).

### editor-27 Click handler attachment
- Spec: `cerbo-link-resolution` / Click handler attachment. Scope: **UI**
- Every rendered page answers clicks on its links, inside tables, lists and quotes too. "Without a page load of the webview" is met by itself.
- Tests: `editor/typing-latency` (keeps preview links working).

### editor-28 Link text preservation
- Spec: `cerbo-link-resolution` / Link text preservation. Scope: **UI**
- The text in the brackets is shown as written, also after the target was renamed. Tests: `editor/cerbo-links`.

### editor-29 Links to an agent memory open the memory
- Spec: `cerbo-link-resolution` / Links to an agent memory open the memory. Scope: **UI**
- A Memory is a resolved target of `cerbo:` links and wikilinks, and opens in the page editor. Now: `cerbruno` opens pages only.
- Backend: `object_list` gives `Memory` entries; `page_list` leaves them out. Port `page-like.ts` (34 lines).
- Tests: `vault/object-tree-memory-links` (opens a memory from a cerbo link and from a wikilink in the preview).

### editor-30 Link resolution
- Spec: `wikilink-editing` / Link resolution. Scope: **UI**
- An object exists when it has `meta.ttl` (or a `page.md`, then "Untitled"). An empty folder does not count. A malformed uuid never becomes a path.
- Backend: `core/src/uri.rs:61`, `core/src/object.rs:822`. UI part: ask the index, never the file system by a raw string.
- Tests: `editor/cerbo-links`. None for an empty folder or malformed uuid at UI level.

### editor-31 Link syntax highlighting
- Spec: `wikilink-editing` / Link syntax highlighting. Scope: **UI**
- Write: editor-07. Reading mode: only wikilinks are marked broken, as the spec says. In the old app a `cerbo:` link to nothing looks good in reading mode; marking it broken too would be an improvement and breaks no spec.
- Port from: `markdown/cerbo-rules.ts` (235 lines). Tests: `editor/cerbo-links`; `vault/outside-objects`.

### editor-32 Link format in page.md
- Spec: `wikilink-editing` / Link format in page.md. Scope: **SHARED**
- Links are `[Text](cerbo:///<uuid>)` with no file name. `core` reads them (`core/src/links.rs:11` `extract_object_refs`); the insertion is editor-19 and editor-49.

### editor-33 Resolve wikilink to page
- *Left out*: `[[Title]]` is plain text.
- Spec: `slug-resolution` / Resolve wikilink to page. Scope: **UI**
- `[[rust ownership]]` must find "Rust Ownership". No match: broken; a click creates the page.
- *Old app gap*: matching is exact and **case-sensitive** (`page-like.ts:28`), so the spec's second scenario fails in the old app. "Offered the option to create" is done by creating at once, which `wikilink-editing` asks for.
- Candidates: notes and memories; temporary objects are left out.
- Backend: no title lookup was found in `core` (only the vault importer has one, `core/src/vault_import/resolve.rs`). Put one in `core`: ignore case, prefer an exact match.
- Tests: `editor/cerbo-links` (shows wikilinks by their title, resolved or broken). None for case.

### editor-34 Title-to-UUID resolution
- *Left out*: only `[[Title]]` was resolved by title.
- Spec: `slug-resolution` / Title-to-UUID resolution. Scope: **UI**
- The lookup is a cache made from the objects. A page just created resolves at once.
- *Old app gap*: with two objects of one title the first silently wins; the spec wants the ambiguity reported. Suggested: a small list of the candidates with type and path on click. This is a new behaviour, so the change has to describe it.
- Backend: the same new `core` function should return all matches. Tests: none.

### editor-35 Human-readable display
- Spec: `slug-resolution` / Human-readable display. Scope: **UI**
- Titles everywhere, uuids only on hover and in "Nothing in this vault has the id …". Now: done for the tree. Backend: `core/src/page.rs:222` `page_list`.

---

## D. Reading mode

`cerbruno` has no reading mode; it always edits. Everything here is new.

Rune: `rune-kit`'s `Markdown` widget draws a document with tables, tasks (`on_task_tx`), links (`on_link_tx`, `link_style`, `link_help` for a tooltip), images by lookup (`images`), code colours, `rune-mermaid` diagrams, and changes to the input before parsing (`input_transform`), and works block by block near the view. Not tried here. Its table sorting, heading anchors and wide-table scrolling have to be checked.

### editor-36 Markdown features rendered
- Spec: `markdown-rendering` / Markdown features rendered. Scope: **UI**
- CommonMark, tables, task lists, `~~strike~~`, bare links (also `www.`), emoji `:name:`, heading anchors in the GitHub form (`#section-137`). Raw HTML in a page is dropped, not shown. A page opens at its top.
- Port from: `markdown/render.ts` (215 lines).
- Tests: `editor/page-preview` (has no preview in the DOM in Write mode; lays out only the blocks near the view).

### editor-37 Cerbo extensions rendered
- Spec: `markdown-rendering` / Cerbo extensions rendered. Scope: **UI**
- `cerbo:` links, `[[Title]]`, `![[file]]`, `assets/` links, mentions, `cerbo:` images with the not-downloaded text, and mermaid diagrams in the colours of the theme. A diagram with an error shows `Mermaid: <message>` and its source. Links to a file not downloaded are muted with a dotted underline.
- `rune-mermaid` is a different engine from the mermaid library: most diagram kinds are listed as supported, but the drawing and the error texts will differ. Fall back to the source when it cannot draw.
- Port from: `markdown/cerbo-rules.ts`, `markdown/cerbo-images.ts`, `mermaid-plugin.ts`.
- Tests: `vault/mermaid-preview` (draws the diagram and reports a broken one); `vault/preview-rendering` (leaves escaped brackets as text).

### editor-38 Toggle task list checkbox state in preview
- Spec: `page-task-list-interaction` / Toggle task list checkbox state in preview. Scope: **UI**
- A click on the box, or `Space` with the box focused, toggles it at once. A click on the text or the rest of the line does not. The view does not move.
- Tests: `vault/preview-rendering` (checks and unchecks a task from the preview and saves the page; does not toggle a task by a click on its text or line); `editor/page-preview` (keeps the view in place when a task far down the page is ticked).

### editor-39 Persist task list checkbox state to markdown source
- Spec: `page-task-list-interaction` / Persist task list checkbox state to markdown source. Scope: **UI**
- The n-th box on the page is the n-th task in the source, not counting those inside code. One character changes; the page is saved at once, without the autosave delay.
- Backend: `core/src/page.rs:43`. Port `task-list.ts` (46 lines). Tests: `vault/preview-rendering` (shows the toggled tasks in the editor text).

### editor-40 Render task list items without bullets in preview
- Spec: `page-task-list-interaction` / Render task list items without bullets in preview. Scope: **UI**
- No bullet; box and text on one line. Tests: `vault/preview-rendering` (renders the task list as checkboxes).

### editor-41 Render larger task list checkboxes in preview
- Spec: `page-task-list-interaction` / Render larger task list checkboxes in preview. Scope: **UI**
- Box 1.1 em; the line height does not change. Tests: none for the size.

### editor-42 Annotation Rendering
- Spec: `semantic-annotations` / Annotation Rendering. Scope: **UI**
- `[Berlin]{schema:Place}` shows "Berlin", not a link, in both modes. Tooltip, two lines: `schema:Place`, `https://schema.org/Place`. Unknown prefix, warning look and `zz:Widget`, `Unknown prefix "zz" in this vault`. While the prefix map is not loaded there is no warning.
- Look in Write: primary colour, dotted underline; unknown `#b45309`, dashed. Reading mode: 12% primary tint, dotted underline, help cursor; unknown red tint, wavy underline.
- Pattern: `\[([^\[\]\n]+)\]\{([A-Za-z_][\w.-]*):([^\s{}\[\]]+)\}`, not in code, not when escaped.
- Now: mentions are styled, but the pattern in `preview.rs` accepts any `{…}`; no type, no tooltip, no warning.
- Backend: `core/src/prefix_map.rs:88` `load_vault`, `:118` `resolve`. The map shown to the UI also holds prefixes from the vault's ontologies: `cerbo_core::semantic::query_prefixes`, joined in `src-tauri/src/semantic.rs:374-384`.
- Tests: `editor/mentions` (shows Berlin styled; marks an unknown prefix; shows the whole markdown with the caret in the mention); `vault/preview-rendering` (tooltip with type and IRI; unknown prefix unresolved).

### editor-43 Code highlighted near the viewport
- Spec: `markdown-rendering` / Code highlighted near the viewport. Scope: **UI**
- Text shows first; a block gets its colours when it comes near the view, within 1 s. A theme change recolours. Colours as in editor-06.
- Port idea from: `markdown/lazy-highlight.ts` (229 lines; work in 8 ms pieces). Tests: `editor/lazy-code-highlight` (colours the last code block within 1 s of scrolling to it).

### editor-44 Preview Scroll Down
- Spec: `preview-scroll-hotkeys` / Preview Scroll Down. Scope: **UI**
- `j` or `Down` scrolls 100 px, smoothly, in reading mode only. Not with a modifier, a focused input or an open dialog. With a tree row focused, the key moves in the tree instead. Must work by the physical key on a non-Latin layout.
- Source: `src/routes/+layout.svelte:254-266`. Tests: `editor/page-preview` (scrolls with j and k).

### editor-45 Preview Scroll Up
- Spec: `preview-scroll-hotkeys` / Preview Scroll Up. Scope: **UI**
- `k` or `Up`, as above, upwards. Tests: same case.

### editor-46 Sidebar Next Page
- Spec: `preview-scroll-hotkeys` / Sidebar Next Page. Scope: **UI** (shared with the sidebar area)
- `J` opens the next object in the visible tree rows and moves the tree focus to it. Skips folders, missing objects, and attachments only another application opens. Wraps around. With nothing open it goes to the first. Reading mode only.
- Source: `stores.svelte.ts` about 1590-1625, `actions.ts:376-396`.
- Tests: `vault/page-navigation` (Shift+J and Shift+K, wrapping around; does not switch pages with Shift+J while typing); `vault/attachment-viewers` (steps onto attachments with Shift+J).

### editor-83 Sidebar Previous Page
- Spec: `preview-scroll-hotkeys` / Sidebar Previous Page. Scope: **UI** (shared with the sidebar area)
- `K`, the same backwards; with nothing open it goes to the last. Tests: same cases.

---

## E. Attachments

### editor-47 Dropped file becomes an Attachment object
- Spec: `editor-attachment-drop` / Dropped file becomes an Attachment object. Scope: **UI**
- Write mode only. Files are stored in the order dropped; the sources stay. In reading mode a drop does nothing.
- The spec's `.cerbo/objects/<uuid>/` is the old layout; it is `vault/<uuid>/` now.
- Backend: `core/src/object.rs:969` `attachment_add`. Rune: `on_drop_files`. Port `editor-attachments.ts:119-150`.
- Tests: `vault/attachment-drop` (drops a file from the file manager).

### editor-48 Dropped fragment becomes an Attachment object
- Spec: `editor-attachment-drop` / Dropped fragment becomes an Attachment object. Scope: **UI**
- What is taken, first match: files → the URL of a single dragged image (web or `data:`) → HTML as `.html` → plain text as `.txt`. A web URL is downloaded, up to 256 MiB.
- Names: the source's name when known, with an extension added from the type; otherwise `dropped-YYYYMMDD-HHMMSS.ext`.
- A drag that began inside Cerbo's own text is an ordinary move of text, not an attachment. Other schemes: "only files and web links can be attached".
- Backend: `core/src/object.rs:992` `attachment_add_bytes_to_page`; `core/src/http.rs:28` `fetch_bytes`, `:73` `fetched_file_name`. The size limit and the joining step are in `src-tauri/src/page.rs:275-289`. Port `attachment-drop.ts:48-283`.
- Rune: `on_drop_text` and `on_drop_files` exist. Whether a drop from a browser gives HTML or image data was not seen; to be checked on Wayland and X11.
- Tests: `vault/attachment-drop` (drops a text fragment as a .txt Attachment).

### editor-49 Reference inserted at the drop point
- Spec: `editor-attachment-drop` / Reference inserted at the drop point. Scope: **UI**
- `![name](cerbo:///<uuid>)` for png, jpg, jpeg, gif, webp, svg, bmp; `[name](cerbo:///<uuid>)` otherwise. Several are joined by a line break. One undo step, caret after the last. Dropped outside the text: at the caret.
- If the text changed while the file was copied, the place moves with it (`rebaseRange`, `attachment-drop.ts:285-310`). If the page was left: `Stored N attachment(s), but the page changed before they could be linked`.
- Tests: `vault/attachment-drop` (drops a text fragment at the pointer, not at the caret, as one undo step).

### editor-50 Pasted file becomes an Attachment object
- Spec: `editor-attachment-drop` / Pasted file becomes an Attachment object. Scope: **UI**
- `Ctrl+V` in Write, first match: copied files → image data (wins over HTML and text) → text, pasted as text. Text that is nothing but absolute paths or `file://` links asks the clipboard for files first. Name: `pasted-YYYYMMDD-HHMMSS.png`.
- Backend: `attachment_add_bytes_to_page`. The clipboard's file list is read with GTK in `src-tauri/src/page.rs:319-349`. Rune: `on_paste_content` with `ClipboardContent` (`files()`, `image()`, `html()`, `text`) replaces that code; to be checked against a file manager.
- Tests: `vault/attachment-drop` (pastes an image as an Attachment at the caret). None for a pasted file.

### editor-51 Drop feedback and failure
- Spec: `editor-attachment-drop` / Drop feedback and failure. Scope: **UI**
- While dragging over the page: dashed primary outline, 6% primary tint, and a 2 px caret where the reference would go.
- Failure: `Could not attach <name>: <why>`; nothing inserted, nothing left in the vault. With several files, the good ones are still attached.
- Backend: `core/src/object.rs:1078` `attachment_create` writes to a temporary place and renames. Rune: `on_drop_hover`, `on_drop_move`.
- Tests: `vault/attachment-drop` (reports a failed copy and inserts no reference). None for the indicator.

### editor-52 Render attachment in page
- Spec: `page-attachments` / Render attachment in page. Scope: **UI**
- Images: editor-08 and editor-37. `[Download PDF](cerbo:///<uuid>)` is a link that opens the viewer or the system application (editor-26).
- Tests: `editor/editor-images`; `vault/attachment-viewers` (shows an image attachment).

### editor-53 List page attachments
- Spec: `page-attachments` / List page attachments. Scope: **UI** (the panel itself may belong to the panels area)
- Right panel, "Attachments": those the page links to, once each, in order of first appearance. States: "Loading...", "No attachments for this page.". A click on a row copies its Markdown reference. Badge "not downloaded". Button "Open with system default app". Reloads after a save that added a reference; the tab shows the count.
- Backend: `core/src/object.rs:1226` `attachment_list`, `:1231` `attachment_infos`. Source: `AttachmentsPanel.svelte` (250 lines).
- Tests: `vault/right-panel-tabs` (attachment count); `vault/attachment-drop`.

### editor-54 Delete page attachment
- Spec: `page-attachments` / Delete page attachment. Scope: **UI**
- Question "Delete attachment?", text `"<title>" will be moved to the vault trash. Links to it in pages stay and stop working.`, button "Delete". The page's text is not changed.
- Backend: `core/src/object.rs:1156` `attachment_delete`. Tests: `vault/attachment-drop` (deletes an attachment from the panel and keeps the page).

### editor-55 Attachment as object
- Spec: `page-attachments` / Attachment as object. Scope: **SHARED** (`core/src/object.rs:969-1130`, `:1264` `detect_mime_type`)

### editor-56 Attachment takes its page's folder
- Spec: `page-attachments` / Attachment takes its page's folder. Scope: **SHARED**
- Done in `core` when the page is passed. The UI must pass the uuid of the page the drop landed on, not of the page open when the copy ends.

---

## F. Outside changes

### editor-57 Active page refresh on filesystem change
- Spec: `current-page-filesystem-sync` / Active page refresh on filesystem change. Scope: **UI**
- With nothing unsaved, the page takes the new text silently in both modes. In Write, only the part that differs is replaced, so caret and scroll stay; the change is not in the undo history. The app's own saves are recognised by content and ignored.
- Now: no watching. A conflict is found only when saving (notice "This page changed elsewhere. Your text is not saved.", "Load the other version" / "Keep mine").
- Backend: the watcher is only in `src-tauri/src/index.rs:217-471`. `core` has none. `cerboid/src/watch.rs:69` has another one that announces `Event::PageChanged`, but does not tell a changed text from changed metadata. Rune: `rune-fs-watch` exists; the `notify` crate used today also works.
- Port: `page-sync.ts:21-66` (`decideExternalPageChange`, own writes).
- Tests: `vault/external-change` (reloads without asking in write mode when nothing is unsaved; …Undo does not bring the draft back, phone suite).

### editor-58 Preview mode reloads from disk
- Spec: `current-page-filesystem-sync` / Preview mode reloads from disk. Scope: **UI**
- As above; the block at the top of the view stays in place. Tests: `vault/external-change` (reloads without asking in preview mode).

### editor-59 Edit mode conflict choice
- Spec: `current-page-filesystem-sync` / Edit mode conflict choice. Scope: **UI**
- With unsaved edits: dialog "External changes detected", text "This page changed on disk. Load the updated version or overwrite it with your current draft.", buttons "Preview diff", "Load changes", "Overwrite" (danger). Keys: `p` previews, arrows move, `Enter` runs the marked one. Autosave waits while the dialog is open.
- The spec says "edit mode" always asks; the old app and its e2e ask only when there are unsaved edits. Keep the old behaviour and correct the spec.
- *Do not copy*: in the old app `Esc` **and a click beside the dialog overwrite the file** (e2e "overwrites on Escape"). That destroys the outside change on a key people press to do nothing. Suggested: `Esc` closes the dialog, leaves both versions, and keeps today's notice bar. This changes a tested behaviour, so the change has to state it.
- *Do not copy*: the keys work at once, so somebody who is typing answers the question without seeing it. Here keys wait for a pause, and what is typed goes on into the page (design 3.10).
- Tests: `vault/external-change` (asks when the open page changes on disk while it has unsaved edits; loads the changes into the editor; overwrites the file with the draft; overwrites on Escape).

### editor-60 Lists follow objects changed outside the app
- Spec: `vault-outside-changes` / Lists follow objects changed outside the app. Scope: **UI**
- An object created, removed or changed in `meta.ttl` outside the app: page list, objects, views and prefix map reload once, 200 ms after things go quiet. Links change between resolved and broken by themselves. Saving a page causes no reload: a new `dateModified` does not count.
- Backend: `src-tauri/src/index.rs:342-440` (`Listed`, `listed`, `list_all`, `apply_changes`, `objects_change_worker`), to be moved to `core`.
- Tests: `vault/outside-objects` (lists a page made outside the app, and a link to it resolves; shows the new title after a rename; drops a page removed outside, and links to it break; does not reload the lists on saving a page).

### editor-61 Ignore unchanged file events
- Spec: `current-page-filesystem-sync` / Ignore unchanged file events. Scope: **UI**
- Same content: no reload, no dialog. Port `page-sync.ts:60-66`. Tests: no case of its own.

### editor-62 On-demand filesystem conflict diff preview
- Spec: `fs-change-diff-preview` / On-demand filesystem conflict diff preview. Scope: **UI**
- "Preview diff" turns the same dialog into a larger one: icon and title on one row, a line diff (old = your draft, new = disk), and only "Load changes" and "Overwrite". No refresh button.
- Port from: `page-sync.ts:68-158`, `ExternalChangeDialog.svelte`. Rune: `rune-kit` has a diff widget.
- Tests: `vault/external-change` (previews the diff).

### editor-63 Approve conflict from diff preview
- Spec: `fs-change-diff-preview` / Approve conflict from diff preview. Scope: **UI**
- Both buttons act and close.
- *Old app bug, do not copy* (`ExternalChangeDialog.svelte:40-60`, `:125-128`): in the diff view the marked button and `Enter` disagree. `Enter` on a marked "Load changes" does nothing; on a marked "Overwrite" it loads.
- Here the comparison has a third button, "Decide later". It is marked first and changes nothing.
- Tests: none from the diff view itself.

### editor-64 Diff preview uses live disk content
- Spec: `fs-change-diff-preview` / Diff preview uses live disk content. Scope: **UI**
- The file is read again when the diff is asked for. Backend: `page_read`. Tests: none.

---

## G. Fullscreen viewer

### editor-65 Open a picture or diagram fullscreen
- Spec: `visual-zoom` / Open a picture or diagram fullscreen. Scope: **UI**
- A click on a picture or drawn diagram in reading mode, in agent messages, and in the image viewer (which also has a "Fullscreen" button). Not for a picture inside a link, a diagram that failed, or at the end of selecting text. Not in Write.
- Failure: "This picture cannot be shown."
- Source: `zoom/ZoomViewer.svelte` (320 lines), `zoom/zoomable.ts` (61).
- Tests: `vault/mermaid-preview` (opens the diagram fullscreen and zooms it); `vault/attachment-viewers` (opens an image attachment fullscreen; zooms). None for a linked picture.

### editor-66 Zoom and pan
- Spec: `visual-zoom` / Zoom and pan. Scope: **UI**
- Opens fitted with a 16 px margin, never above 100%. Range 10% to 1000%; one step is ×1.25. The wheel zooms at the pointer, factor `exp(-px * 0.002)`; dragging pans. Double click: ×2 at that point when fitted, otherwise fit. A resized window fits again.
- Buttons, in order: Zoom out, percentage, Zoom in, "Fit to screen" (`0`), "100%" (Actual size, `1`), Close (`Esc`). Keys: `+` or `=`, `-` or `_`, `0`, `1`.
- A diagram is drawn again at the zoomed size.
- Port from: `zoom/zoom-math.ts` (62 lines). Rune: `ImageZoom` with `Preview` in `rune-kit` is a full-window image viewer with a zoom bar. It differs: step √2, a plain wheel pans and `Ctrl`+wheel zooms, the first `Esc` only fits. The spec says wheel zooms and Esc closes, so it cannot be used as it is.
- Tests: `vault/mermaid-preview`, `vault/attachment-viewers`.

### editor-67 Close the fullscreen viewer
- Spec: `visual-zoom` / Close the fullscreen viewer. Scope: **UI** (its phone scenario is out)
- `Esc`, the close button, or a click beside the content that was not the end of a drag. The page stays open in the same mode. No other hotkey works meanwhile.
- Tests: `vault/mermaid-preview` (closes on Esc and keeps the page in preview).

---

## H. Speed

The 137 KB page is the e2e fixture. `cerbruno`'s README reports 10 to 11 ms per typed character at 200 KB, before any of the features above.

### editor-68 Keystroke-to-paint budget
- Spec: `editor-input-performance` / Keystroke-to-paint budget. Scope: **UI**
- 95th percentile at most 16 ms on 137 KB. Now `preview.rs` parses the whole page on a change; element-level reveal, link state and code colours must not add another full pass per key.
- Tests: `editor/typing-latency` (types 137 characters into the 137 KB page without losing any; into a small page).

### editor-69 Deferred work does not block input
- Spec: `editor-input-performance` / Deferred work does not block input. Scope: **UI**
- Saving, colours, diagrams, outline and link lookup happen off the keystroke. Now: saving is on a worker thread (`cerbruno/src/worker.rs`). Tests: `editor/typing-latency`.

### editor-70 Text visible soon after opening
- Spec: `page-open-performance` / Text visible soon after opening. Scope: **UI**
- 137 KB within 300 ms, both modes. Tests: `editor/page-switch-timing` (opens the 137 KB page from a small one).

### editor-71 No long freeze while a page opens
- Spec: `page-open-performance` / No long freeze while a page opens. Scope: **UI**
- No frame gap above 200 ms in the 3 s after opening. Tests: `editor/page-switch-timing`.

### editor-72 Leaving a page is immediate
- Spec: `page-open-performance` / Leaving a page is immediate. Scope: **UI**
- At most 100 ms. The save of the page left must not hold the next one up. Tests: `editor/page-switch-timing` (leaves the 137 KB page for a small one).

### editor-73 Hidden modes do no work
- Spec: `page-open-performance` / Hidden modes do no work. Scope: **UI**
- Only the mode shown parses and draws. Tests: `editor/page-preview` (has no preview in the DOM in Write mode); `editor/typing-latency` (keeps the preview unrendered).

### editor-74 Budgets checked by an automated test
- Spec: `page-open-performance` / Budgets checked by an automated test. Scope: **UI** (as a `cerbruno` test)
- Print the times always; fail on them only when asked, since they hold on the reference machine and not in CI. `cerbruno` needs its own version: the present one measures browser frames.

### editor-75 Rendered once per change
- Spec: `markdown-rendering` / Rendered once per change. Scope: **UI**
- Opening parses the page once. Parsed again only when text, titles, attachments, prefixes or theme change. Tests: `editor/page-preview`.

---

## I. Shared, elsewhere or out

### editor-76 HackMD Annotation Syntax
- Spec: `semantic-annotations` / HackMD Annotation Syntax. Scope: **SHARED**
- Extracted on save by `core/src/annotations.rs:22` `extract_annotations`. Its pattern is looser than the UI's and also matches inside code blocks, so a "mention" in a code sample is stored though never drawn. Existing difference; not part of the port.

### editor-77 Annotation Extraction
- Spec: `semantic-annotations` / Annotation Extraction. Scope: **SHARED**
- `core/src/annotations.rs:199` `page_write_with_annotations`, reached through `page_write`. Every save, a ticked task too, must go through `page_write`.

### editor-78 Unresolvable prefixes are kept and reported
- Spec: `semantic-annotations` / Unresolvable prefixes are kept and reported. Scope: **SHARED** (`core/src/annotations.rs:86`)
- The warning in the UI is the look and tooltip of editor-42.

### editor-79 Vault path shown in the selector
- Spec: `vault-selector` (delta of `improve-editor-experience`) / Vault path shown in the selector. Scope: **UI**, to be built in the vault area
- Name and absolute path on each row; a long path is cut in the middle with `…`, keeping the start and the last folder; the full path on hover. Port `vault-path.ts`.

### editor-80 Agent messages sanitized
- Spec: `markdown-rendering` / Agent messages sanitized. Scope: **UI**, to be built in the agent area
- What remains without a webview: the same renderer as reading mode without task toggling and outline, raw HTML never shown as controls, and only `http`, `https`, `mailto`, `tel` and `cerbo` links followed. Script removal has no meaning here.

### editor-81 Wide tables
- Spec: `markdown-rendering` / Wide tables measured without page relayouts. Scope: **UI**
- What the person sees is ported: a table wider than the page scrolls sideways in its own box with a shadow at the edge that hides content; a click or `Enter` on a header sorts the rows shown, and pressing again turns the order round (the first press should sort ascending; that default comes from the `tablesort` package and was not checked). Numbers by value (currency signs, `%`, separators), text in natural order, empty cells last. The page's text never changes, and the order is lost when the page is drawn again.
- The measuring order and the 20 ms limit are about browser layout: **not ported**.
- Port from: `markdown-tables.ts:16-60` (comparison).
- Tests: `vault/markdown-tables` (scrolls only the table that does not fit; sorts by a header click without changing the page text).

### editor-82 Live preview on the phone
- Spec: `live-preview-editing` / Live preview on the phone. Scope: **OUT**: phone. (`editor/phone-write-mode`)

---

## Behaviour in the code but in no spec of this area

- editor-84. **Emoji picker**: `:` and at least two characters, after a line start, space or punctuation (not in `10:30`, `https:` or code). Names that start with the text first, at most 40. Inserts `:name:`. `Esc` closes the picker and stays in Write. `editor-pickers.ts:86-110`. Tests: `vault/link-picker` (offers emoji; does not offer emoji for a time, a URL or code; keeps Escape for the emoji picker). The emoji table comes from a JavaScript package; `rune-kit` has its own (`markdown/emoji.rs`), whose names have to be compared.
- editor-85. **Mention prefix picker**: `[Label]{` lists the vault's prefixes with their namespaces, starts-with first, and inserts `prefix:`. `editor-pickers.ts:112`. Tests: `vault/link-picker` (offers the prefixes of the vault for a mention).
- shell-17. **Interface zoom**: 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200%; `Ctrl+Shift+Plus`, `Ctrl+Shift+Minus`, a reset, and the ⋯ menu. Kept as `zoom` in `ui.toml` (`core/src/ui_settings.rs:46`, `load` `:70`, `save` `:79`). `actions.ts:495-523`, `zoom.ts`. Tests: `vault/interface-zoom`. The `visual-zoom` spec is only about the fullscreen viewer.
- viewers-98. **Image viewer header**: `W × H`, "100%" / "Fit", and "This image cannot be shown.".
- **Title follows the first heading**, **undo per page for 8 pages**, **double click to edit**, **format toolbar**: see editor-04.
- shell-106 to 109. **Outline**: reading mode tells the outline which heading is on top and scrolls to one on request (panels area).
- **Reload of the object list for an unknown uuid**: see editor-08.

## Where the old app does not meet its own specs

| Entry | What is missing |
|---|---|
| editor-21 | typing `](cerbo://` does not open the list before `)` (from the code) |
| editor-21 | the full URL is not shown |
| editor-33 | wikilinks are case-sensitive |
| editor-34 | two objects of one title: no word about it |
| editor-04 | no file picker for attachments |
| editor-59 | asks only with unsaved edits, the spec says always |
| editor-63 | Enter in the diff view runs the wrong action |

The delta specs still name `cerbo://objects/<uuid>` and `.cerbo/objects/`. The code uses `cerbo:///<uuid>` and `vault/<uuid>/`.

## To move into `core`, so both apps share it

| What | Where it is | Lines |
|---|---|---|
| Vault watcher: page text changed, object list changed | `src-tauri/src/index.rs:217-471` | about 250 |
| Prefix map for the UI (vault, ontologies) | `src-tauri/src/semantic.rs:374-384` | 11 |
| Fetch a URL as an attachment, 256 MiB limit | `src-tauri/src/page.rs:275-289` | 15 |
| Save a cursor position with the existence check | `src-tauri/src/page.rs:160-165` | 6 |
| Open an attachment, refusing one not downloaded | `src-tauri/src/page.rs:363-383` | 20 |
| Title lookup: ignore case, all matches | nowhere; `page-like.ts` is exact only | 34 |
| How each kind of object opens | `cerbo-open.ts` | 41 |
| Task toggle by number | `task-list.ts` | 46 |

The rest (pickers, drop and paste rules, formatting, cursor, tables, zoom arithmetic) is plain logic without a webview. It fits in `cerbruno` as modules with unit tests taken from the existing `*.test.ts` files.

## Suggested order

1. Object index, prefix map and watcher (editor-57, 60): links, pickers and images all wait for them.
2. Links: state, following, wikilinks, memories (editor-07, 25 to 35).
3. Reading mode with tasks, mentions, images and tables (editor-36 to 46, 81, 83).
4. Pickers (editor-14 to 24).
5. Element-level reveal, clickable tasks, code colours, images and tables in Write (editor-02 to 09).
6. Attachments (editor-47 to 54).
7. Conflict dialog and diff (editor-59 to 64), cursor position (editor-11 to 13).
8. Fullscreen viewer (editor-65 to 67). Speed tests run from step 2 on.
