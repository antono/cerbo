# Inventory: preview, outline, attachment viewers, zoom viewer

Area: rendered page preview, code highlighting, Mermaid, task boxes, preview
links, outline panel, attachments panel, image and PDF viewers, fullscreen
zoom viewer.

Specs: `markdown-rendering`, `preview-scroll-hotkeys`, `object-viewers`,
`page-attachments`, `desktop-outline-panel`, `visual-zoom`,
`page-task-list-interaction`. Neighbouring specs whose behaviour shows up in
the preview: `external-links`, `cerbo-link-resolution`, `semantic-annotations`,
`page-open-performance`, `current-page-filesystem-sync`, `vault-git-lfs`.

Method: written from the specs, the source and the e2e files. Nothing was built
or run. "Spec: none" marks behaviour that exists only in code. Paths are
relative to the repository root; `lib/` means `src/lib/`, `e2e/` specs are
named without `e2e/specs/`.

Not in this area: Write mode (editor, live preview, image and table widgets in
the editor), attachment drop and paste, canvas, database and ontology viewers,
Links/Agent/History panels, tree. They are mentioned only where they meet the
preview.

## 0. Where spec and code differ

1. **There is no text viewer.** Only image and PDF attachments open inside
   Cerbo. `.txt`, `.md` and everything else open in the system application.
2. **`page-attachments` "Render attachment in page"** asks for a download link
   for a PDF. The code has none: the link opens the PDF viewer.
3. **`assets/<file>` links and `![[file]]` links are dead.** The click calls
   `attachment_open` with the *page's* uuid, and the command answers
   `Not an attachment: <uuid>`. Images from `assets/` still render.
4. **Task toggle counts lines, the renderer counts parsed items**
   (`lib/task-list.ts`). They disagree when a fence has a language
   (only a bare fence line is recognised, so its closing line is taken for an
   opening one), for tasks in block quotes (`> - [ ]`) and for `1)` lists. The
   wrong line can be toggled, or none. Do not port: use source offsets.
5. **A link to another vault** is refused in the preview (`Links to other
   vaults cannot be opened yet.`) although the agent chat can open one.
6. `visual-zoom` does not mention the `1` key or the double click; both exist.
7. `preview-scroll-hotkeys` does not mention arrow keys, smooth scrolling or
   that Shift+J / Shift+K wrap around; all exist.
8. `markdown-rendering` lists the URL schemes allowed in agent messages without
   `tg:`; the code allows it.
9. `[[Title|alias]]` is not supported by the preview renderer (the whole text
   is taken as the title), though `comparableText` in the outline knows it.
10. The outline shows raw markdown: `## **Notes**` is listed as `**Notes**`.
11. Lazy layout of preview blocks excludes Mermaid diagrams on purpose.
12. The `object-viewers` plugin contract (a folder per viewer found at build
    time) is a Vite mechanism. Native: a trait plus a static registry.

## 1. Features

Weight: 1 small, 2 medium, 3 large. Verdict `port` unless stated.

### 1.1 Markdown rendering

| id | feature | exact behaviour that matters | spec requirement | current source file | existing e2e spec | weight | verdict |
|---|---|---|---|---|---|---|---|
| preview-01 | Headings | h1-h6, ATX and setext. h1 2.25rem/800 with a bottom border, h2 1.75rem/700, h3 1.375rem/600 | markdown-rendering: Markdown features rendered | lib/markdown/render.ts, lib/PageEditor.svelte (styles) | editor/page-preview | 1 | port |
| preview-02 | Heading ids | GitHub slug of the rendered text; repeats get `-1`, `-2`; numbering restarts at each render. Used only as target of `#id` links. Not made in agent chat | same | lib/markdown/render.ts | none (unit: render.test.ts) | 1 | port |
| preview-03 | Inline marks | bold, italic, inline code, `~~x~~` and single `~x~` (no space inside the edges), hard break by two spaces, backslash escapes | same | lib/markdown/render.ts | none (unit: golden.test.ts) | 2 | port |
| preview-04 | Lists | bulleted, ordered, nested, mixed; start number kept | same | lib/markdown/render.ts | vault/preview-rendering | 2 | port |
| preview-05 | Block quotes | nested; 4px primary border on the left, accent background | same | lib/markdown/render.ts | none | 1 | port |
| preview-06 | Rule and indented code | `---`; an indented block is code without a language | same | lib/markdown/render.ts | none | 1 | port |
| preview-07 | Raw HTML dropped | tags and comments render as nothing, their inner text stays: `Raw <b>HTML</b> and a<br>break` gives `Raw HTML and abreak`. No `<br>` line break | same | lib/markdown/render.ts | none (unit: golden.test.ts) | 1 | port |
| preview-08 | Autolinks | `<https://...>`, bare `http(s)://` and mail addresses, bare `www.x.y` (opens as `http://www.x.y`). `README.md`, `main.rs`, `example.com` stay text | same | lib/markdown/render.ts | none (unit) | 1 | port |
| preview-09 | Emoji shortcodes | full GitHub set, `:rocket:`; emoticons such as `:)` stay text; unknown names stay text | same | lib/markdown/render.ts | none (unit) | 1 | port |
| preview-10 | No footnotes, no typography | `Note[^1]` stays text; quotes and dashes are not changed | none | lib/markdown/render.ts | none (unit) | 1 | port |
| preview-11 | Theme and measure | padding 2.5rem 3rem 5rem, line height 1.7, text 1.05rem of 15px; colours from the app palette, light and dark. A temporary object uses the temporary background | none | lib/PageEditor.svelte, src/app.css | none | 2 | port |
| preview-12 | Text selection and copy | text can be selected across blocks and copied; the agent quote feature reads this selection | none (used by desktop-agent-panel) | lib/PageEditor.svelte | vault/agent-panel | 3 | port |

### 1.2 Cerbo syntax

| id | feature | exact behaviour that matters | spec requirement | current source file | existing e2e spec | weight | verdict |
|---|---|---|---|---|---|---|---|
| preview-13 | Wikilink, resolved | `[[Title]]`, not empty, no `]`; exact title match with a Note or a Memory (temporary objects excluded); Notes win over Memories. Click opens it | markdown-rendering: Cerbo extensions; cerbo-link-resolution: links to memory | lib/markdown/cerbo-rules.ts, lib/page-like.ts | vault/object-tree-memory-links, vault/preview-rendering | 2 | skip: `[[Title]]` is not a link (decision of the user) |
| preview-14 | Wikilink, broken | red with dashed underline; click creates a page with that title and opens it | same | lib/markdown/cerbo-rules.ts, lib/wikilink-plugin.ts | none | 1 | skip: `[[Title]]` is not a link (decision of the user) |
| preview-15 | No Cerbo syntax in code | Annotations inside inline code or fences stay text | same | lib/markdown/cerbo-rules.ts | none (unit) | 1 | port |
| preview-16 | Wiki image embed | `![[x.png]]` for png, jpg, jpeg, gif, svg, webp: image from `<vault>/<slug>/assets/<file>`, slug = title slug | page-attachments: Render attachment (legacy form) | lib/markdown/cerbo-rules.ts | none (unit) | 1 | skip: `[[Title]]` is not a link (decision of the user) |
| preview-17 | Wiki file embed | other `![[file]]`: link reading `📎 file`. The click is broken today (section 0.3) | none | lib/markdown/cerbo-rules.ts, lib/wikilink-plugin.ts | none | 1 | skip: `[[Title]]` is not a link (decision of the user) |
| preview-18 | Annotation | `[text]{prefix:Type}`: text with 12% primary tint and dotted underline, help cursor, never a link. Tooltip: `schema:Place`, new line, full IRI | semantic-annotations: Annotation Rendering | lib/markdown/cerbo-rules.ts, lib/mention-plugin.ts | vault/preview-rendering | 2 | port |
| preview-19 | Annotation, unknown prefix | wavy red (#dc2626) underline; tooltip second line `Unknown prefix "nope" in this vault` | same | same | vault/preview-rendering | 1 | port |
| preview-20 | Annotation before prefixes load | tooltip holds only the written type, no warning; re-render when the map arrives | none | lib/markdown/cerbo-rules.ts, lib/stores.svelte.ts:1321 | none | 1 | port |
| preview-21 | Escaped annotation | `\[Not]{schema:Place}` stays text | semantic-annotations: syntax | lib/markdown/cerbo-rules.ts | vault/preview-rendering | 1 | port |
| preview-22 | Object link | `cerbo:///<uuid>` or `cerbo://<this vault>/<uuid>` is an object link; link text kept as written | cerbo-link-resolution: rendering, text preservation | lib/markdown/cerbo-rules.ts, lib/cerbo-uri.ts | vault/preview-rendering, vault/object-tree-memory-links | 1 | port |
| preview-23 | Object link, foreign vault | marked foreign; click shows the error `Links to other vaults cannot be opened yet.` and the page stays | cerbo-link-resolution | lib/wikilink-plugin.ts | none (unit) | 1 | port |
| preview-24 | Invalid cerbo URIs | `cerbo://<uuid>`, `cerbo://objects/<uuid>`, terms with `#`, `cerbo://system/...` are not object links; clicking does nothing | cerbo-uri-scheme | lib/cerbo-uri.ts | none (unit) | 1 | port |
| preview-25 | Link to an attachment not downloaded | muted, dotted; tooltip `Not downloaded: its bytes are still on the LFS server; the next sync downloads it` | vault-git-lfs: Missing attachment content | lib/markdown/cerbo-rules.ts | none (unit) | 1 | port |

### 1.3 Images

| id | feature | exact behaviour that matters | spec requirement | current source file | existing e2e spec | weight | verdict |
|---|---|---|---|---|---|---|---|
| preview-26 | Attachment image | `![alt](cerbo:///<uuid>)` shows the file path the backend gives for the object; never build a vault path. Max width 100%, never enlarged, centred, rounded, shadow, checkerboard behind transparency | page-attachments: Render attachment in page | lib/markdown/cerbo-images.ts | vault/attachment-drop, vault/vault-git-lfs-offline | 2 | port |
| preview-27 | Image formats | png, jpg, jpeg, gif (animated), webp, avif, svg, bmp, ico | object-viewers: Choosing a viewer | lib/viewers/image/ | vault/attachment-viewers (png) | 2 | port |
| preview-28 | Placeholder for missing bytes | dashed muted box `<name>: not downloaded` (`Attachment: not downloaded` without a name), same tooltip as preview-25 | vault-git-lfs | lib/markdown/cerbo-images.ts | vault/vault-git-lfs-offline | 1 | port |
| preview-29 | Placeholder turns into the image | after a sync downloads the bytes, without reopening the page | vault-git-lfs | lib/object-refresh.ts, lib/PageEditor.svelte | vault/vault-git-lfs-offline | 1 | port |
| preview-30 | Unknown object image | object not in the list yet: ask for one reload. Misses within 150 ms share one reload; each uuid is asked once until the page changes | none | lib/object-refresh.ts | vault/outside-objects | 1 | port |
| preview-31 | Web image | `![x](https://...)` is loaded from the web as written. Native code must fetch it itself (async, size limit, error state) | none | lib/markdown/cerbo-images.ts | none | 2 | port; see open questions |
| preview-32 | Asset image | `![x](assets/a%20b.png)` or `./assets/...`: percent-decoded, from the page's slug folder | none (legacy) | lib/markdown/cerbo-rules.ts | none (unit) | 1 | port |

### 1.4 Code, diagrams, tables

| id | feature | exact behaviour that matters | spec requirement | current source file | existing e2e spec | weight | verdict |
|---|---|---|---|---|---|---|---|
| preview-33 | Code block | bordered, padding 1.25rem, monospace 0.875rem, scrolls sideways, whitespace kept. Language is the first word of the fence info (`js {1}` is `js`) | markdown-rendering: features | lib/markdown/render.ts | editor/lazy-code-highlight | 1 | port |
| preview-34 | Syntax colours | Material Theme Lighter (light) and Palenight (dark); no or unknown language stays plain | markdown-rendering: Code highlighted near the viewport | lib/markdown/highlight.ts | editor/lazy-code-highlight | 2 | port |
| preview-35 | Lazy colouring | only blocks within one viewport above or below; work in slices of at most 8 ms; blocks that move away leave the queue. 137 KB page: fewer than 30 blocks coloured at start, the last one within 1 s after scrolling to it | same | lib/markdown/lazy-highlight.ts | editor/lazy-code-highlight | 2 | port |
| preview-36 | Colour cache and theme switch | cache of 500 by theme, language and text; a theme switch recolours near blocks now, others when they come near | same | lib/markdown/highlight.ts, lazy-highlight.ts | none (unit) | 1 | port |
| preview-37 | Mermaid diagram | fence `mermaid`, any case; source shown muted until drawn; one at a time; cache of 200 by theme and source; empty source skipped | markdown-rendering: Markdown features rendered | lib/mermaid-plugin.ts | vault/mermaid-preview | 3 | port |
| preview-38 | Mermaid error | red bordered box: `Mermaid: <error>` and the source below; the rest of the page renders | same | lib/mermaid-plugin.ts | vault/mermaid-preview | 1 | port |
| preview-39 | Mermaid theme | `default` in light, `dark` in dark; redrawn on switch | same | lib/mermaid-plugin.ts | none | 1 | port |
| preview-40 | Table | uppercase 0.75rem header, zebra rows, column alignment, inline marks and links in cells | markdown-rendering | lib/PageEditor.svelte, lib/markdown/render.ts | vault/markdown-tables, vault/mermaid-preview | 2 | port |
| preview-41 | Wide table scrolls alone | only the table scrolls sideways, not the page; the box takes focus and arrow keys scroll it | markdown-rendering: Wide tables measured without page relayouts | lib/markdown-tables.ts | vault/markdown-tables | 1 | port |
| preview-42 | Edge shadows | start shadow when scrolled more than 1px, end shadow while more than 1px remains hidden; none when the table fits | same | lib/markdown-tables.ts | vault/markdown-tables | 1 | port |
| preview-43 | Sort by column | click or Enter on a header: ascending, then descending; signs `↕`, `↑`, `↓`; only with header and body rows. Source unchanged; next render restores source order; does not enter Write mode | markdown-rendering: Markdown features rendered | lib/markdown-tables.ts | vault/markdown-tables | 2 | port |
| preview-44 | Sort order | numbers by value (9, 20, 137), text naturally and without case, empty cells after filled ones when ascending. Algorithm in section 2.4 | same | lib/markdown-tables.ts | vault/markdown-tables | 1 | port |

### 1.5 Task lists

| id | feature | exact behaviour that matters | spec requirement | current source file | existing e2e spec | weight | verdict |
|---|---|---|---|---|---|---|---|
| preview-45 | Task items | `- [ ]`, `- [x]`, `- [X]`, also ordered and nested; no bullet; `- a [ ] b` is not a task | page-task-list-interaction: without bullets | lib/markdown/render.ts | vault/preview-rendering | 1 | port |
| preview-46 | Larger boxes | 1.1em | page-task-list-interaction: larger checkboxes | lib/PageEditor.svelte | none | 1 | port |
| preview-47 | Toggle | click on the box, or Space with focus. Clicking the item's text or a link in it does not toggle | page-task-list-interaction: Toggle | lib/task-list.ts, lib/PageEditor.svelte | vault/preview-rendering | 1 | port |
| preview-48 | Toggle saved at once | pending autosave cancelled, only that line's mark changes, written immediately; text returned by the backend adopted; a failure goes to the app's error notice | page-task-list-interaction: Persist | lib/PageEditor.svelte, lib/task-list.ts | vault/preview-rendering | 2 | port |
| preview-49 | View does not move on toggle | ticking `open task 60` of the 137 KB page keeps the position within 3px | none | lib/PageEditor.svelte | editor/page-preview | 1 | port |

### 1.6 Links and the pointer

| id | feature | exact behaviour that matters | spec requirement | current source file | existing e2e spec | weight | verdict |
|---|---|---|---|---|---|---|---|
| preview-50 | Outside links | `http`, `https`, `mailto`, `tel`, `tg` open in the system application; middle and Ctrl click too | external-links: External link schemes, Telegram links | lib/link-guard.ts, lib/wikilink-plugin.ts | none (unit) | 1 | port |
| preview-51 | Link in the page | `#heading-id` scrolls to the heading | none | lib/wikilink-plugin.ts | none (unit) | 1 | port |
| preview-52 | Other links do nothing | relative, old or unknown links never navigate | none | lib/link-guard.ts | none (unit) | 1 | port |
| preview-53 | Address popover | on hover and on keyboard focus: the address in monospace, 6px below the link, above it when there is no room, 8px from the window edge, takes no pointer events. Hides on leave, blur, Esc, press, scroll. None for an empty target or `#` | external-links: Link address popover | lib/link-preview.ts | none (unit) | 1 | port |
| preview-54 | Double click enters Write mode | on text, not on links, buttons, boxes, inputs, labels or table headers; the word selection is dropped | object-view-modes | lib/PageEditor.svelte | vault/dblclick-edit | 1 | port |
| preview-55 | Where an object link goes | page -> viewer -> memory as page -> attachment in the system application -> view -> `Nothing in this vault has the id <uuid>.` | object-viewers: Opening through a viewer | lib/cerbo-open.ts | vault/database-viewer, vault/attachment-viewers | 2 | port |

### 1.7 Preview life cycle

| id | feature | exact behaviour that matters | spec requirement | current source file | existing e2e spec | weight | verdict |
|---|---|---|---|---|---|---|---|
| preview-56 | Preview exists only in preview mode | nothing is rendered while writing | page-open-performance: Hidden modes do no work | lib/PageEditor.svelte | editor/page-preview, editor/typing-latency | 1 | port |
| preview-57 | Opening shows text soon | built in pieces of 12,000 characters cut at block boundaries, one per frame; opening another page stops the build | page-open-performance: Text visible soon, No long freeze, Leaving is immediate | lib/PageEditor.svelte, lib/markdown/render.ts | editor/page-switch-timing | 3 | port |
| preview-58 | Far blocks cost nothing | only blocks near the viewport are laid out (CSS `content-visibility`), except diagrams | same | lib/PageEditor.svelte | editor/page-preview | 2 | port the effect; the CSS mechanism is webview specific |
| preview-59 | Rendered once per change | re-render when text, titles, objects or prefixes change; an equal result touches nothing | markdown-rendering: Rendered once per change | lib/PageEditor.svelte | none | 1 | port |
| preview-60 | Scroll position | a new page starts at the top; a re-render of the same page keeps the first visible block in place (block index plus offset, corrected above 0.5px) | none | lib/PageEditor.svelte | editor/page-preview, vault/external-change | 2 | port |
| preview-61 | Reload from disk | the shown page changed outside: preview reloads without asking | current-page-filesystem-sync: Preview mode reloads from disk | lib/PageEditor.svelte | vault/external-change | 1 | port |
| preview-62 | Viewing changes no file | opening and reading a page writes nothing | page-crud | lib/PageEditor.svelte | vault/page-view-clean | 1 | port |
| preview-63 | Mode switch | `i` or Ctrl+I writes, Esc returns to preview, Ctrl+E toggles; round 44px button at the bottom right, 1rem in, tooltips `Switch to preview` / `Switch to edit`. Shared with the editor area | object-view-modes | lib/PageEditor.svelte | vault/page-navigation, editor/write-mode | 1 | port |

### 1.8 Keys in the preview

| id | feature | exact behaviour that matters | spec requirement | current source file | existing e2e spec | weight | verdict |
|---|---|---|---|---|---|---|---|
| preview-64 | Scroll down and up | `j` or Down +100px, `k` or Up -100px, smooth. Only in preview mode, no input focused, no dialog, no Ctrl/Alt/Meta | preview-scroll-hotkeys: Scroll Down, Scroll Up | src/routes/+layout.svelte:233 | editor/page-preview | 1 | port |
| preview-65 | Works on any layout | keys are matched by physical position on non-Latin layouts (Cyrillic) | keyboard-shortcuts | lib/actions.ts (`pressedKey`) | none | 1 | port |
| preview-66 | Tree keeps its own keys | a focused tree row handles `j`/`k` itself | none | src/routes/+layout.svelte | none | 1 | port |
| preview-67 | Next and previous page | Shift+J, Shift+K: next or previous visible tree row that opens as a page or in a viewer; wraps around; starts from the shown object; not while typing | preview-scroll-hotkeys: Sidebar Next Page, Previous Page | lib/stores.svelte.ts:1590 | vault/page-navigation, vault/attachment-viewers | 1 | port |

### 1.9 Outline panel

| id | feature | exact behaviour that matters | spec requirement | current source file | existing e2e spec | weight | verdict |
|---|---|---|---|---|---|---|---|
| preview-68 | Heading list | panel title `Outline`; ATX and setext headings in order; code, front matter, HTML blocks and empty headings skipped. Algorithm in section 2.4 | desktop-outline-panel: Outline lists headings | lib/outline.ts, lib/OutlinePanel.svelte | vault/right-panel-tabs | 2 | port |
| preview-69 | Indent | by nesting, not by level: a page starting at `##` starts at depth 0, a skipped level counts one step; 0.6rem + 0.9rem per depth | same | lib/outline.ts | vault/right-panel-tabs (levels) | 1 | port |
| preview-70 | Item | one line, cut with an ellipsis; tooltip holds the whole heading | same | lib/OutlinePanel.svelte | vault/right-panel-tabs | 1 | port |
| preview-71 | Empty state | `This page has no headings.` | same | lib/OutlinePanel.svelte | vault/right-panel-tabs | 1 | port |
| preview-72 | Follows typing | from the unsaved text; a hidden panel parses nothing | desktop-outline-panel: Outline follows edits | lib/OutlinePanel.svelte | vault/right-panel-tabs | 1 | port |
| preview-73 | Jump in preview | the heading comes to the top of the view (e2e accepts -2 to 60px) | desktop-outline-panel: Jump to heading | lib/PageEditor.svelte | vault/right-panel-tabs | 2 | port |
| preview-74 | Jump in Write mode | editor focused, cursor at the start of the heading's line, line at the top | same | lib/PageEditor.svelte | vault/right-panel-tabs | 1 | port |
| preview-75 | Current heading | last heading at or above the top edge (8px tolerance in preview, 4px in Write mode); none above the first. Updated at most every 120 ms, only while the tab is shown. Bold, primary border on the left | desktop-outline-panel: Current heading is marked | lib/outline.ts, lib/PageEditor.svelte | vault/right-panel-tabs | 2 | port |
| preview-76 | Jump holds the mark | a jumped-to heading that cannot reach the top (end of page) stays marked until the user scrolls, presses a key or the pointer, or the view moves more than 2px from where the jump settled | same | lib/outline.ts (`createJumpHold`) | vault/right-panel-tabs | 1 | port |
| preview-77 | Panel keeps its scroll | switching right tabs and back keeps the outline's position; the tab strip stays in view | desktop-right-panel | lib/RightSidebarPanel.svelte | vault/right-panel-tabs | 1 | port |
| preview-78 | Outline in a narrow window | the same tabs inside the right sheet, opened from the toolbar's More menu; jump and mark work there | desktop-responsive-layout | lib/RightSidebarPanel.svelte | vault/right-panel-tabs | 1 | port |

### 1.10 Attachments panel

| id | feature | exact behaviour that matters | spec requirement | current source file | existing e2e spec | weight | verdict |
|---|---|---|---|---|---|---|---|
| preview-79 | List | title `Attachments`; `Loading...`; `No attachments for this page.`; the newest request wins; reloaded after a save that added attachments | page-attachments: List page attachments | lib/AttachmentsPanel.svelte | vault/attachment-drop | 1 | port |
| preview-80 | Tab badge | number of attachments, `99+` above 99, no badge at 0; filled when a page opens even if the panel is hidden. Ctrl+Alt+1 selects the tab | desktop-right-panel | lib/right-panels.ts, lib/stores.svelte.ts | vault/right-panel-tabs | 1 | port |
| preview-81 | Copy link | click on a row copies `![name](cerbo:///uuid)` for an image, `[name](cerbo:///uuid)` otherwise; `\`, `[`, `]` in the name escaped. Tooltip `Click to copy markdown link` | page-attachments | lib/AttachmentsPanel.svelte, lib/attachment-drop.ts:53 | none | 1 | port |
| preview-82 | Open outside | hover action `Open with system default app`, also for images and PDFs. Disabled with `Not downloaded yet: sync to download it` | page-attachments | lib/AttachmentsPanel.svelte | none | 1 | port |
| preview-83 | Delete | hover action `Delete attachment`; dialog `Delete attachment?`, `"<title>" will be moved to the vault trash. Links to it in pages stay and stop working.`, button `Delete` then `Deleting…`. The page text stays | page-attachments: Delete page attachment | lib/AttachmentsPanel.svelte | vault/attachment-drop | 1 | port |
| preview-84 | Not downloaded tag | `not downloaded`, tooltip `Its bytes are still on the LFS server; the next sync downloads it` | vault-git-lfs | lib/AttachmentsPanel.svelte | none | 1 | port |

### 1.11 Object viewers

| id | feature | exact behaviour that matters | spec requirement | current source file | existing e2e spec | weight | verdict |
|---|---|---|---|---|---|---|---|
| preview-85 | Registry | a viewer has id, label, icon, priority, match, component; highest priority wins, ties go to the first. Attachments match by the extension of the file, else of the title | object-viewers: Viewer plugin contract, Choosing a viewer | lib/viewers/registry.ts | none (unit) | 1 | port |
| preview-86 | Opening | pushes to history, closes a diff or other main view, sets the window title `<title> — ...` | object-viewers: Opening through a viewer | lib/cerbo-open.ts, lib/stores.svelte.ts | vault/attachment-viewers | 1 | port |
| preview-87 | States | `Loading…`; `No viewer “<id>” is installed.`; `The <label> viewer failed to load: <error>`; `<title> has no file.`; `<title> is not downloaded: its bytes are still on the LFS server; the next sync downloads it.` | object-viewers | lib/viewers/ObjectViewer.svelte | none | 1 | port |
| preview-88 | Header | icon and title; for attachments the action `Open in the default application` | object-viewers | lib/viewers/ViewerHeader.svelte | vault/attachment-viewers | 1 | port |
| preview-89 | Rename in the header | click on the title (tooltip `Rename`) edits it with the text selected; Enter or blur saves, Esc cancels, empty or equal is ignored. A new object opens in this state. An attachment keeps its file name on disk | object-viewers | lib/viewers/ViewerHeader.svelte | vault/object-tree | 1 | port |
| preview-90 | Right panel for viewed objects | without a page: only Links, Agent, History. A remembered tab that is missing shows Agent, and the memory is kept | object-viewers: Right panel per object kind | lib/right-panels.ts, lib/panel-subject.ts | vault/database-viewer | 1 | port |
| preview-91 | Image viewer | size `137 × 137`; starts fitted, never enlarged; button `100%` / `Fit`; scrolls at 100%; button `Fullscreen`; click on the picture opens fullscreen; checkerboard; error `This image cannot be shown.` | object-viewers | lib/viewers/image/ | vault/attachment-viewers | 2 | port |
| preview-92 | PDF viewer | all pages in one column; `1 page` / `137 pages`; `Loading…`; `This PDF cannot be shown: <error>` | object-viewers | lib/viewers/pdf/ | vault/attachment-viewers | 3 | port |
| preview-93 | PDF drawn lazily | pages within 600px of the view are drawn; others are placeholders of page 1's size | none | lib/viewers/pdf/ | none | 1 | port |
| preview-94 | PDF zoom | `Zoom out`, `<n>%` (tooltip `Fit width`, resets), `Zoom in`; 0.5, 0.75, 1, 1.25, 1.5, 2, 3 of the fit width (view minus 40px); disabled at the ends; reset for each object; pages redrawn sharp | object-viewers | lib/viewers/pdf/ | vault/attachment-viewers | 1 | port |
| preview-95 | No text layer in PDFs | no selection, search or links today | none | lib/viewers/pdf/ | none | 1 | skip: does not exist today, nothing to port |
| preview-96 | Other files | open in the system application, no viewer | object-viewers: Choosing a viewer | lib/cerbo-open.ts | none | 1 | port |

### 1.12 Fullscreen zoom viewer

| id | feature | exact behaviour that matters | spec requirement | current source file | existing e2e spec | weight | verdict |
|---|---|---|---|---|---|---|---|
| preview-97 | Open | click on a picture (not inside a link) or a drawn diagram (not on a link in it, not a failed one); ignored while text is selected; zoom-in cursor. In pages, viewers and agent chat | visual-zoom: Open a picture or diagram fullscreen | lib/zoom/ | vault/mermaid-preview, vault/attachment-viewers | 1 | port |
| preview-98 | Fit at start | 16px margin, never above 100%; refitted when the window changes size | visual-zoom: Zoom and pan | lib/zoom/zoom-math.ts | vault/mermaid-preview | 1 | port |
| preview-99 | Buttons | bottom centre: `Zoom out (−)`, percent, `Zoom in (+)`, `Fit to screen (0)`, `Actual size (1)` (text `100%`), `Close (Esc)`; steps of ×1.25 | same | lib/zoom/ | vault/mermaid-preview, vault/attachment-viewers | 1 | port |
| preview-100 | Keys | `+` `=`, `-` `_`, `0` fit, `1` actual size, Esc closes. Every other key is swallowed so nothing behind reacts | visual-zoom: Zoom and pan, Close | lib/zoom/ | vault/mermaid-preview | 1 | port |
| preview-101 | Wheel | smooth zoom, the point under the pointer stays: factor `exp(-px * 0.002)` | visual-zoom: Zoom and pan | lib/zoom/zoom-math.ts | vault/mermaid-preview | 1 | port |
| preview-102 | Drag and pinch | drag moves; pinch zooms at its centre (trackpad and touch) | same | lib/zoom/ | none | 1 | port |
| preview-103 | Double click | from fit: ×2 at the point; otherwise back to fit | none | lib/zoom/ | none | 1 | port |
| preview-104 | Limits | 10% to 1000%; percent rounded | visual-zoom | lib/zoom/zoom-math.ts | none (unit) | 1 | port |
| preview-105 | Sharp vector content | diagrams and SVG are redrawn at the zoomed size, not stretched | visual-zoom: Zoom and pan | lib/zoom/ | vault/mermaid-preview | 2 | port |
| preview-106 | Close | Esc, button, or click on the backdrop (moved at most 2px); the page keeps mode and position | visual-zoom: Close the fullscreen viewer | lib/zoom/ | vault/mermaid-preview | 1 | port |
| preview-107 | Name and error | dialog named by the alt text, else `Picture`; `This picture cannot be shown.` | none | lib/zoom/ | none | 1 | port |

### 1.13 Agent messages (same renderer)

| id | feature | exact behaviour that matters | spec requirement | current source file | existing e2e spec | weight | verdict |
|---|---|---|---|---|---|---|---|
| preview-108 | Chat rendering | same blocks; no heading ids; task boxes disabled; `[[x]]` and annotations stay text; `cerbo:` links work, foreign ones switch vault or say `The link points to a vault that is not registered here (<id>).` | markdown-rendering: Agent messages sanitized | lib/agent/markdown.ts, AgentMarkdown.svelte | vault/agent-panel | 1 | port |
| preview-109 | Code header in chat | language and `Copy code`, which reads `Copied` for 1.5 s | desktop-agent-panel | lib/agent/AgentMarkdown.svelte | vault/agent-panel | 1 | port |
| preview-110 | Allowed schemes in chat | http(s), mailto, tel, tg, cerbo; other links are inert | markdown-rendering: Agent messages sanitized | lib/agent/markdown.ts | none | 1 | port |
| preview-111 | HTML sanitizing | DOMPurify pass | same | lib/agent/markdown.ts | none | 1 | skip: webview specific; a native renderer makes widgets, and raw HTML is dropped (preview-07) |
| preview-112 | Streaming | the message is rendered again at each chunk; only the last block should be rebuilt | none | lib/agent/AgentMarkdown.svelte | vault/agent-panel | 2 | port |

### 1.14 Webview or phone only

| id | feature | exact behaviour that matters | spec requirement | current source file | existing e2e spec | weight | verdict |
|---|---|---|---|---|---|---|---|
| preview-113 | Asset protocol and `attachment_bytes` | files reach the page through `convertFileSrc` or raw bytes | none | src-tauri/src/lib.rs, page.rs:390 | none | 1 | skip: webview specific; read the file path |
| preview-114 | Phone sized preview | finger sized controls, system bar insets | desktop-responsive-layout | lib/PageEditor.svelte | phone runs of the specs in section 4 | 1 | skip the Android parts; the narrow desktop window stays (preview-78) |

114 rows: 111 to port, 3 skipped outright (95, 111, 113), and 114 in part.
Interface zoom (Ctrl+Shift+Plus / Minus / 0; 50% to 200%, saved in `ui.toml`)
belongs to the shell area, but the preview must follow it.

## 2. Backend

### 2.1 Tauri commands

The native app is a Rust process: call the core function directly, off the main
thread, instead of a command.

| command (args) | file | core function |
|---|---|---|
| `page_read(uuid)` | src-tauri/src/page.rs | `cerbo_core::page::page_read` |
| `page_write(uuid, content)` | src-tauri/src/page.rs | `cerbo_core::page::page_write`; returns the final text, adopt it |
| `page_list()` | src-tauri/src/page.rs | page list for wikilinks; Memories are not in it |
| `page_create(title, slug?, virtualPath?)` | src-tauri/src/page.rs:24 | for a broken wikilink |
| `vault_objects_list(vaultId)` | src-tauri/src/vault.rs:56 | `cerbo_core::vault::list_vault_objects(&ctx, &vault_path)` (core/src/vault.rs:111) -> `VaultObject { uuid, title, object_type, file: Option<String>, not_downloaded }` |
| `object_list()` | src-tauri/src/object.rs:13 | `cerbo_core::object::object_list` (core/src/object.rs:822) |
| `prefix_map_get()` | src-tauri/src/semantic.rs:374 | `PrefixMap::load_vault`, then `semantic::query_prefixes(map, vault)` (core/src/semantic/query.rs:128) |
| `attachment_list(uuid)` | src-tauri/src/page.rs | `object::attachment_infos` (core/src/object.rs:1231) -> `AttachmentInfo { uuid, title, mime_type, not_downloaded }` |
| `attachment_delete(uuid)` | src-tauri/src/page.rs | `object::attachment_delete` (:1156). The attachment's uuid, never the page's |
| `attachment_open(uuid)` | src-tauri/src/page.rs:363 | `object::attachment_file_path` (:1162) and `not_downloaded_error` (:1202), then the system opener |
| `attachment_bytes(uuid)` | src-tauri/src/page.rs:390 | not needed natively |
| `vault_update_last_page(...)` | src-tauri/src/vault.rs | remembers the open page |
| opener plugin `openUrl(url)` | plugin | `gtk::UriLauncher` / `gtk::FileLauncher` |

Adding attachments (`attachment_add`, `attachment_upload`, `attachment_fetch`,
`clipboard_file_paths`) belongs to the editor area.

Error texts from core: `Object not found: <uuid>`, `Not an attachment: <uuid>`,
`<title> is not downloaded: its bytes are still on the vault's LFS server; the
next sync downloads it`.

### 2.2 Events

| event | payload | source | use |
|---|---|---|---|
| `page-file-changed` | `{ vaultId, uuid }` | src-tauri/src/index.rs `page_change_worker` | reload the shown page |
| `vault-objects-changed` | `{ vaultId }` | src-tauri/src/index.rs `objects_change_worker` | reload titles, objects, views and prefixes, then render again |
| daemon `page_changed` | `{ kind, vault, page, change, origin }` | cerboid | reload the object list and the attachments panel when a not downloaded attachment changed |

### 2.3 Logic in src-tauri that core lacks

- **Change reporting** (src-tauri/src/index.rs, about 395-475): two workers on
  the vault watcher. Each collects changes until the vault is quiet for
  `PAGE_CHANGE_DEBOUNCE` (200 ms), then sends one `page-file-changed` per page whose
  `page.md` exists, and one `vault-objects-changed` per burst, only when what
  the lists show really changed. Take it over or move it to core with a
  callback in place of `app.emit`.
- **`temporary::ctx_for(app, uuid)`** (src-tauri/src/temporary.rs:16): the
  context of the temporary store when it holds `uuid`, else the vault's. Used
  by every page and attachment command.
- **`off_main`** (src-tauri/src/page.rs): work runs on a worker, one at a time,
  and guide warnings are passed to the UI.

### 2.4 Logic in TypeScript that core lacks

Each is pure and has unit tests to port with it.

**Headings** - `extractHeadings(markdown: string): Heading[]`,
`{ level, text, offset, line }` (lib/outline.ts, 273 lines). Line scanner:

1. Skip front matter: first line `---`, up to `---` or `...`; if it never
   closes, it is a rule.
2. Fences: up to 3 spaces, 3 or more of one character; closed by the same
   character, at least as long, with nothing after it.
3. Skip the seven CommonMark HTML block kinds.
4. ATX: `^ {0,3}(#{1,6})[ \t]+(.*?)[ \t]*$`; closing `#`s need a space before
   them; empty headings are skipped.
5. Setext: `=` or `-` under a paragraph; several lines are joined by a space,
   the offset is that of the first line. Never inside a list item or a quote.

With a parser that gives source offsets this can come from the parse; keep the
unit cases. TypeScript offsets are UTF-16 units; Rust ones are bytes, and
GtkTextBuffer counts characters. Convert.

**Nesting** - `outlineDepths`: stack of levels; pop while the top is >= the
level, push, depth = size - 1.

**Current heading** - `currentHeadingIndex(count, topOf, edge)`: binary search
for the last top at or above the edge, -1 for none; a held jump wins.

**Pairing** - `pairRenderedHeadings`: needed only because the outline and the
renderer parse separately. With one parse it goes away.

**Task toggle** - `toggleTaskListItemAtIndex(content, index, checked)`
(lib/task-list.ts, 46 lines). Replace: keep the byte offset of each task mark
from the parse and change that one character.

**Table cells** - `parseCellNumber`, `compareCells` (lib/markdown-tables.ts):
number = optional sign (`-`, `+`, `−`), optional currency (`$€£¥₽₴`), digits
with groups, optional currency or `%`. Spaces, no-break spaces and `'` are
removed. With both `,` and `.`, the later one is the decimal separator. With
`,` alone, `^\d{1,3}(,\d{3})+$` is grouping (`1,234` = 1234), otherwise a
decimal comma (`1,5` = 1.5). Two numbers compare by value; else empty after
filled; else natural order without case.

**Title slug** - `titleToSlug`: lowercase, NFKD, drop diacritics, drop anything
outside `[a-z0-9\s-]`, spaces and `_` to `-`, collapse and trim `-`. Compare
with core/src/slug.rs before writing a second one.

**Annotation** - regex
`\[([^\[\]\n]+)\]\{([A-Za-z_][\w.-]*):([^\s{}\[\]]+)\}`; IRI = namespace +
local name. Core has `PrefixMap::resolve` (core/src/prefix_map.rs).

**Object URIs** - lib/cerbo-uri.ts; core has the same in core/src/uri.rs
(`parse_object`, `object_uuid_in`). Use core.

**Opening an object** - `openTarget` (lib/cerbo-open.ts): order in preview-55.

**Zoom maths** - lib/zoom/zoom-math.ts: scale 0.1 to 10, step 1.25;
`zoomAt`: `s = clamp(scale * f)`, `k = s / scale`, `x' = at.x - (at.x - x) * k`,
same for y; `fit`: `min(1, (W - 32) / w, (H - 32) / h)`, centred.

**Object refresh** - lib/object-refresh.ts: rule in preview-30.

## 3. User-visible strings

`[e2e]`: an e2e test compares this text.

| where | strings |
|---|---|
| Preview | `Switch to preview`, `Switch to edit`, `Links to other vaults cannot be opened yet.`, `Nothing in this vault has the id <uuid>.` |
| Annotations | `<prefix>:<Type>` + IRI [e2e], `Unknown prefix "<p>" in this vault` [e2e] |
| Not downloaded | `<name>: not downloaded` [e2e: contains `not downloaded`], `Not downloaded: its bytes are still on the LFS server; the next sync downloads it` |
| Mermaid | `Mermaid: <error>` [e2e] |
| Outline | `Outline`, `This page has no headings.`, heading text as tooltip [e2e] |
| Attachments | `Attachments`, `Loading...`, `No attachments for this page.`, `Click to copy markdown link`, `Open with system default app`, `Not downloaded yet: sync to download it`, `Delete attachment`, `Delete attachment?`, `"<title>" will be moved to the vault trash. Links to it in pages stay and stop working.`, `Delete`, `Deleting…`, `not downloaded`, `Its bytes are still on the LFS server; the next sync downloads it` |
| Viewer | `Rename`, `Open in the default application`, and the states of preview-87 |
| Image viewer | `<W> × <H>` [e2e `1 × 1`], `100%`, `Fit`, `Fullscreen`, `This image cannot be shown.` |
| PDF viewer | `1 page`, `<n> pages` [e2e `2 pages`], `Zoom out`, `<n>%` [e2e], `Fit width`, `Zoom in`, `Loading…`, `This PDF cannot be shown: <error>` |
| Zoom viewer | `Zoom out (−)`, `Zoom in (+)`, `Fit to screen (0)`, `Actual size (1)`, `100%`, `Close (Esc)`, `<n>%` [e2e `100%`, `125%`], `Picture`, `This picture cannot be shown.` |
| Agent chat | `Copy code`, `Copied`, `The link points to a vault that is not registered here (<id>).` |

The current suite finds most things by test id, not by text. Give the GTK
widgets the same names (`widget_name` or accessible id), so scenarios carry
over: `page-preview`, `floating-mode`, `outline-panel`, `outline-item`,
`outline-empty`, `right-tabs`, `right-tab-<id>`, `right-panel-<id>`,
`right-tab-badge-<id>`, `attachment-not-downloaded`, `image-viewer`,
`image-size`, `image-fit`, `image-fullscreen`, `image-viewer-img`,
`pdf-viewer`, `pdf-page-count`, `pdf-zoom`, `pdf-page`, `viewer-title`,
`viewer-title-input`, `viewer-open-externally`, `zoom-viewer`, `zoom-stage`,
`zoom-content`, `zoom-out`, `zoom-percent`, `zoom-in`, `zoom-fit`,
`zoom-actual`, `zoom-close`, `link-href-popover`, `agent-markdown`,
`agent-code-copy`.

## 4. e2e scenarios to carry over

Fixtures to reuse: `e2e/fixtures/large-page.ts` (exactly 137 KB, length
sensitive) and `e2e/fixtures/attachments.ts` (1×1 `dot.png`, 2-page
`paper.pdf`, page `Files`).

- editor/page-preview: no preview in Write mode, rendered after switching.
- editor/page-preview: `j` and `k` scroll the preview.
- editor/page-preview: ticking a far task keeps the view within 3px.
- editor/lazy-code-highlight: fewer than 30 blocks coloured at start; the last within 1 s after scrolling.
- editor/page-switch-timing: the 137 KB page opens and is left within the budget, per mode.
- editor/typing-latency: nothing is rendered in the hidden preview while typing.
- editor/typing-latency: an object link in the 137 KB preview opens the index page.
- vault/preview-rendering: three annotations with type and IRI in the tooltip.
- vault/preview-rendering: unknown prefix is marked; escaped brackets stay text.
- vault/preview-rendering: boxes show unchecked, checked, unchecked.
- vault/preview-rendering: checking and unchecking changes only that line in the file.
- vault/preview-rendering: clicking a task's text or link does not toggle it.
- vault/preview-rendering: a toggle is visible in the editor.
- vault/preview-rendering: wikilink opens the page, object link leads back (narrow window).
- vault/mermaid-preview: diagram drawn with its labels, broken one shows the error, table beside them renders.
- vault/mermaid-preview: diagram fullscreen: button ×1.25, percent, wheel, sharp, 100%, fit; Esc keeps preview mode.
- vault/attachment-viewers: image opens with `1 × 1`, window title and the external open action.
- vault/attachment-viewers: image fullscreen 100% to 125%, Esc closes.
- vault/attachment-viewers: PDF shows `2 pages` and page 1 has ink.
- vault/attachment-viewers: PDF at 125% is 25% wider.
- vault/attachment-viewers: Shift+J and Shift+K step onto attachments.
- vault/markdown-tables: only the wide table scrolls, with edge shadows.
- vault/markdown-tables: sort 9, 20, 137, then reversed; file unchanged; still in preview.
- vault/dblclick-edit: double click on text writes, on a link does not.
- vault/page-view-clean: viewing leaves the files untouched.
- vault/page-navigation: Ctrl+E toggles; Shift+J / Shift+K follow the tree and wrap; not while typing.
- vault/external-change: a change on disk shows in preview without a question.
- vault/outside-objects: objects made outside the app show up.
- vault/right-panel-tabs: attachment badge shows the count, none at zero.
- vault/right-panel-tabs: outline lists `Plan`, `Budget`, `Risks` with levels 1, 2, 2 and skips code.
- vault/right-panel-tabs: a heading appears in the outline as it is typed.
- vault/right-panel-tabs: jump in Write mode puts the cursor on the heading and marks it.
- vault/right-panel-tabs: empty state without headings.
- vault/right-panel-tabs: outline keeps its scroll across tab switches.
- vault/right-panel-tabs: scrolling marks the heading, back at the top `Section 1`.
- vault/right-panel-tabs: setext headings are listed.
- vault/right-panel-tabs: jump in preview brings `Section 45` to the top and marks it.
- vault/right-panel-tabs: scrolling the preview marks `Section 10`.
- vault/right-panel-tabs: the same in the sheet of a narrow window.
- vault/attachment-drop: delete an attachment from the panel; page and its text stay.
- vault/vault-git-lfs-offline: attachment shown as not downloaded while the server is away; the next sync shows the image.
- vault/object-tree-memory-links: a memory opens from an object link and from a wikilink.
- vault/object-tree: image opens from its tree row; renaming an attachment keeps its file.
- vault/database-viewer: object link opens a database; right panel shows Links, Agent, History.
- vault/agent-panel: chat messages render markdown.

Not covered today, worth adding: broken wikilink creates a page, address
popover, copying a link from the attachments panel, drag and double click in
the zoom viewer, theme switch, task under a fence with a language.

Do not carry over: the check that only near blocks are laid out by
`content-visibility` (page-preview) and the counting of IPC commands
(`countCommands` in right-panel-tabs); both read the webview.

## 5. Hard parts in GTK4

### 5.1 The preview itself (12, 57, 58, 60)

Parse once into a block model with source offsets, build widgets from it.
`pulldown-cmark` 0.13 is already a dependency of core, gives byte offsets
(`into_offset_iter`) and has tables, task lists and strikethrough. Wikilinks,
annotations, emoji, bare links and single `~` need an own pass over text
events. Watch out: a parser splits `[text]{a:b}` and `[[x]]` into several text
events, so merge neighbours first. `comrak` is the alternative.

Two designs:

- **A. One read-only `GtkTextView`**, tags for text, child anchors for tables,
  images, diagrams, boxes. Selection across blocks works by itself, as do
  heading positions (marks) and far text costing little. Weaker: quote borders
  and code backgrounds need custom drawing; anchored children do not follow the
  view's width by themselves; selection does not enter them.
- **B. One widget per block** in a box. Simple styling, easy to rebuild only
  changed blocks. Weaker: no selection across blocks, and about 2,300 blocks
  in the 137 KB page, so far ones need virtualising with estimated heights.

Recommended: **A**, because of preview-12 and the 137 KB budget. Prototype it
against the large fixture first; every other part depends on this choice.
In both, insert in slices from an idle callback, drop the build when the page
changes, and keep the top block by index and offset over a rebuild.

### 5.2 Mermaid (37-39, 105)

mermaid.js needs a browser. Options, best first:

1. A Rust renderer giving SVG. Candidates on crates.io (seen 2026-12-30, **not
   tested**): `merman` 0.14, `mermaid-rs-renderer` 0.3 (says 23 diagram types).
   Output will differ from mermaid.js.
2. A hidden WebKitGTK 6 view (`webkit6` 0.6) running the bundled mermaid.js:
   same output, but brings the web engine back.
3. Showing the source only: loses the feature.

Try 1 on the fixture diagrams and real pages; decide with the user. Keep the
SVG, not a bitmap, and draw it again at each zoom level.

### 5.3 PDF (92-94)

`poppler-rs` 0.26 draws to cairo. Draw pages on a worker into textures for the
visible range, cancel stale work, cap memory. Poppler documents are not to be
shared between threads: keep one on its own worker. New dependency for
`nix/deps.nix` and `devenv.nix`; poppler is GPL while Cerbo is
LGPL-3.0-or-later, so the licence of the shipped app needs a decision.

### 5.4 Code colours (34-36)

`syntect` on a worker with the two Material themes converted to `.tmTheme`, or
GtkSourceView's language files. syntect's default set lacks some languages
(TypeScript among them); `two-face` adds them. Colours will not match shiki
exactly. Apply tags on the main thread in slices.

### 5.5 Zoom viewer (97-107)

A custom widget over the whole window: `snapshot` with offset and scale,
`GestureDrag`, `GestureZoom`, `EventControllerScroll`, a key controller in the
capture phase so nothing behind reacts. Bitmaps scale as textures; SVG is drawn
again by librsvg or `resvg` at the new size. The maths ports as it is.

### 5.6 Tables (40-44)

A grid in a horizontal `ScrolledWindow`; sort the row model and place the rows
again. Shadows from the adjustment's `changed` and `value-changed`. The box
must let vertical wheel events through to the page.

### 5.7 Images (26-32)

Decode off the main thread. `gdk::Texture` reads PNG, JPEG and TIFF only, so
webp, avif, gif, bmp, ico and svg need glycin or gdk-pixbuf loaders, packed in
the Nix build. Animated GIFs need a paintable with a timer. Reserve the height
before decoding, or the text jumps.

### 5.8 Outline positions (73-76)

Design A: a mark per heading and `iter_location`. GtkTextView computes line
heights lazily, so a jump far down can land wrong at first: scroll with
`scroll_to_mark`, then correct once validated. Mind the jump hold: ignore
scroll changes made by the jump itself.

## 6. Open questions

1. Mermaid: is output that differs from mermaid.js acceptable, or must a web
   engine stay for it?
2. Are poppler (GPL) and its size acceptable?
3. Must text be selectable across tables and code blocks, or is it enough
   within running text? This decides 5.1.
4. `assets/` and `![[file]]` links are dead today: repair, or drop?
5. Web images: load them as now (the page's author then sees a request), or
   ask first?
6. Is a text viewer wanted? None exists today.
7. Should foreign vault links from a page open, as they do from the chat?
