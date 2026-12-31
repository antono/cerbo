# Proposal

## Why

Opening a large page blocks the app. A 137 KB page freezes the window for
about 2 s, and leaving it freezes it for another 0.7 s (measured 2026-12-18 in
the built app). Three causes:

- Carta parses the page twice with remark: about 300 ms each time.
- Carta's hidden write overlay highlights the whole text with shiki, even while
  the page is in preview. The result is a 1.9 MB HTML string in an element
  nobody sees.
- The table edge-shadow code forces about 2000 full-page layouts.

Carta also needs a plain-textarea fallback for pages over 50 KB, and that
fallback loses syntax colours. markdown-it renders the same page in 18 ms.
CodeMirror 6 draws only the visible lines and parses incrementally, so
neither fallback is needed.

## What Changes

- **Write tab becomes a Live Preview editor on CodeMirror 6.** Markdown stays
  the text the user edits. Outside the line or block under the caret, syntax
  marks are hidden and the text is styled as it will read:
  - headings and emphasis;
  - links and cerbo links, with their resolved title;
  - images;
  - task checkboxes;
  - tables;
  - code blocks.

  Moving the caret onto an element shows its markdown again. The same editor
  serves pages of every size, so the plain-textarea fallback for large pages
  is removed.
- **Preview tab stays a reading view.** It is rendered by markdown-it with
  Cerbo's own rules:
  - cerbo links and wikilinks;
  - mentions;
  - mermaid;
  - task lists;
  - heading anchors;
  - emoji;
  - sortable tables;
  - attachment images.

  Code is highlighted with shiki only for blocks near the visible part of the
  page. The text is rendered once per page open.
- **Agent chat uses the same markdown-it renderer.** Its HTML stays sanitized.
  The `carta-md` and `@cartamd/*` dependencies are removed.
- **Kept as they are:**
  - the editing features that hang off the editor: link and emoji pickers,
    mention completion, attachment drop and paste, caret and scroll restore,
    the outline, autosave and the external-change prompt;
  - the hotkeys `i`, `Ctrl+I` and `Esc`.
- **Table edge shadows** read every table's size first and only then write
  attributes, so the browser lays the page out once.
- **Opening a page gets a budget:**
  - text visible within 300 ms;
  - no main-thread task longer than 200 ms;
  - leaving a page within 100 ms.

## Capabilities

### New Capabilities

- `live-preview-editing`: how the write tab shows markdown. Covers hiding and
  revealing syntax around the caret, the inline widgets (links, images, task
  boxes), and keeping the stored markdown byte-for-byte what the user typed.
- `markdown-rendering`: one renderer for the preview and the agent chat. Covers
  the markdown features and Cerbo extensions it must render, lazy code
  highlighting, and sanitizing agent output.
- `page-open-performance`: time budgets for opening, switching and leaving
  pages, measured on the 137 KB fixture page.

### Modified Capabilities

- `page-crud`: the "Unified Editor Interface" requirement. The Write tab becomes
  the Live Preview editor. Code highlighting, emoji shortcodes and the
  attachment picker stay, and so do the mode hotkeys.

## Impact

- **Frontend:**
  - Rewritten or replaced:
    - `PageEditor.svelte`;
    - `wikilink-plugin.ts`, `mention-plugin.ts`, `mermaid-plugin.ts`, the task-list plugin;
    - `WikilinkAutocomplete.svelte`;
    - `editor-attachments.ts`, `editor-performance.ts`, `PlainMarkdownInput.svelte` (removed);
    - `agent/markdown.ts`, `agent/AgentMarkdown.svelte`;
    - the `.carta-renderer` lookups in `+layout.svelte`;
    - `markdown-tables.ts`.
  - New modules for the CodeMirror setup and the markdown-it renderer.
- **Dependencies:**
  - Added: `@codemirror/*`, `@lezer/markdown`, `markdown-it` and its plugins.
  - Removed: `carta-md`, `@cartamd/*`.
  - `bun.lock` and `nix/bun.nix` are regenerated.
- **Tests:**
  - About 21 e2e spec files use `.carta-input` and `.carta-renderer` selectors and
    move to stable `data-testid`s.
  - Unit tests for the plugins are ported.
- **Android:** the same editor runs in the phone WebView, and phone e2e covers it.
- **Related change:** the typing budget from `improve-editor-experience`
  (`editor-input-performance`) still applies, now without the large-page
  fallback.

## Non-goals

- A third "source" mode with all syntax always visible.
- WYSIWYG editing on ProseMirror (Tiptap or Milkdown).
- Rendering markdown in Rust.
- Any change to the stored markdown format or to `page.md` files.
- New markdown features beyond what Carta renders today.
