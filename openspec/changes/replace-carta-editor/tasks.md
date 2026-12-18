# Tasks

## 1. Baseline and test hooks

- [x] 1.1 Turn the profiling spec into `e2e/specs/editor/page-switch-timing.e2e.ts`. It measures open time and the longest frame gap for small → 137 KB and 137 KB → small, in preview and in Write mode, prints the numbers, and asserts the `page-open-performance` budgets only with `CERBO_SWITCH_BUDGET=1`. Verify: it runs green on current Carta, and its printed baseline (~2 s of blocking) is recorded in `design.md` Context.
- [x] 1.2 Add `data-testid="page-editor-input"` and `data-testid="page-preview"` to the current Carta editor. Add e2e helpers in `e2e/specs/editor-helpers.ts`: `editorInput()`, `preview()`, `typeInEditor()`, `editorText()`, `setEditorText()`. Move all 21 spec files off `.carta-*` selectors. Verify: `grep -r "carta-" e2e/specs` is empty and the full e2e suite passes. Specs reach the editor text, the caret and typing only through these helpers (`caret()`, `setCaret()`, `selectInEditor()`, `withEditor()` ...), so step 3 changes only `editor-helpers.ts`. Known flake, pre-existing: `markdown-tables.e2e.ts` (the sort check's `aria-sort` and the phone shadow check) also fails on the HEAD version of the spec with `.carta-renderer` on the same build, in 5 of 6 alternating runs (the step's version: 5 of 6 too), likely because Carta's second `render()` replaces the preview DOM (not proven); expected to be fixed by 2.6/2.7.

## 2. markdown-it renderer (preview and chat)

- [x] 2.1 Add `markdown-it`, `markdown-it-emoji`, `markdown-it-anchor` and `shiki` with `bun add`, then regenerate `nix/bun.nix`. Verify: `nix build .#cerbo-desktop` succeeds.
- [x] 2.2 Write `src/lib/markdown/render.ts` with `createRenderer({ page })`:
  - GFM, emoji, anchors with the outline's slug;
  - task list with `data-task-index`;
  - `fence` output for mermaid and for `pre[data-lang]`.

  Verify: vitest renders the fixture page and checks heading ids, task indexes and fence output.
- [x] 2.3 Port the wikilink, cerbo-link and image rules (resolved and broken links, `asset:`, pending and not-downloaded images) and the mention rule from the mdast plugins into markdown-it rules. Move shared image resolution to `cerbo-images.ts`. Verify: the existing `wikilink`, `mention-plugin` and `task-list-plugin` tests run against the new renderer and pass.
- [x] 2.4 Write a golden parity test: render the fixture page and every `test-vault` page with Carta's `renderSSR` and with the new renderer, and compare the element structure after normalising whitespace and attribute order. Verify: vitest passes, and any accepted differences are listed in the test with a reason.
- [x] 2.5 Lazy shiki (D6): `IntersectionObserver` plus an idle-chunk queue, a cache by language, code and theme, and a theme switch. Verify: vitest with a fake observer; in e2e, the last code block of the fixture page is coloured within 1 s of scrolling to it.
- [x] 2.6 Fix the table measuring in `markdown-tables.ts` (D7): all reads, then the changed writes, in one frame. Verify: the existing table e2e (sort, scroll shadows on desktop and phone) passes, and a vitest with 137 tables counts one read pass.
- [x] 2.7 Switch the page preview in `PageEditor.svelte` to the new renderer: render once per open or change, no preview DOM in Write mode, and `content-visibility: auto` on top-level blocks except mermaid. Move the click, task-toggle, mermaid, tables and outline hooks onto it, and replace the `.carta-renderer` lookups in `+layout.svelte`. Verify: the preview, task-list, wikilink, outline and scroll-hotkey e2e specs pass on desktop and phone. A re-render keeps the block at the top of the view in place (scroll anchor in `PageEditor.svelte`), checked by the tick test in `page-preview.e2e.ts` on the 137 KB page; phone runs: `preview-rendering.e2e.ts` (task tick, wikilink, cerbo link) and `right-panel-tabs.e2e.ts` (outline jump and mark in Preview).
- [x] 2.8 Switch the agent chat (`agent/markdown.ts`, `AgentMarkdown.svelte`) to `createRenderer({ page: false })` with `sanitizeAgentHtml`. Verify: agent-panel e2e passes; vitest checks that `<script>` and `onerror` are stripped and that a GFM table renders.

## 3. CodeMirror Write mode

- [x] 3.1 Add `@codemirror/state`, `view`, `commands`, `language`, `lang-markdown`, `language-data` and `@lezer/markdown`, then regenerate `nix/bun.nix`. Write `MarkdownEditor.svelte`:
  - one `EditorView`, an `EditorState` per page with an LRU of 8;
  - history, line wrapping;
  - a light and a dark `HighlightStyle` that cover markdown and the common code tags (keyword, string, number, function, type, property, operator, meta), coloured after material-theme-lighter and palenight (D4);
  - the state cache is owned by `PageEditor` and passed in, so the Write/Preview toggle (which destroys the view) keeps each page's undo history.

  Verify: vitest mounts it, edits and undoes, remounts with the same cache and still undoes, and highlights a `ts` fence with different keyword and string classes (`markdown-editor-state.test.ts`); `write-mode.e2e.ts` checks undo after Esc / `i` and more than one colour in a `ts` fence; `bun run check` is clean.
- [x] 3.2 Replace the Carta write input in `PageEditor.svelte` with `MarkdownEditor`: content binding, autosave, the external-change dialog, the hotkeys (`Esc` only without an open picker), the formatting toolbar and `Mod-b` / `Mod-i` (`markdown-format.ts`), `data-testid`. Remove `PlainMarkdownInput.svelte` and the size thresholds in `editor-performance.ts`. Verify: page CRUD, autosave, external-change and keyboard e2e specs pass on desktop and phone.
- [x] 3.3 Port the link, emoji and mention pickers to a `ViewPlugin` trigger plus the existing Svelte dropdown at `coordsAtPos`, with insertion as one undo step. Verify: the link-picker, wikilink-autocomplete and mention e2e specs pass, the phone run included.
- [x] 3.4 Port attachment drop and paste (`editor-attachments.ts`) to `domEventHandlers` and `dispatch`, with the drop caret at `coordsAtPos`. Verify: editor-attachment-drop e2e and its vitest pass.
- [x] 3.5 Port caret and scroll restore and outline jumps to CodeMirror selection and scroll, keeping the `cursor.toml` format. Verify: editor-position-restore and outline e2e specs pass; a `cursor.toml` written before the change restores the same caret.
- [x] 3.6 Typing budget: run `typing-latency.e2e.ts` on the 137 KB page without the plain fallback. Verify: no keystroke is lost; p95 is printed, and with `CERBO_LATENCY_BUDGET=1` on the reference machine it is ≤ 16 ms.

## 4. Live preview

- [ ] 4.1 Live-preview `ViewPlugin` (D2):
  - replace and mark decorations over the visible ranges for headings, emphasis, strike, inline code, links, quotes, lists and code fences;
  - inline elements revealed on touch, block elements revealed by block.

  Verify: vitest over `EditorState` checks which ranges are hidden for a set of caret positions; e2e checks `## Section 137` shows without `## ` away from the caret and with it on the line.
- [ ] 4.2 Caret movement across hidden marks: arrows, Home/End, click on styled text. Verify: e2e arrow walk into a link and a click on a heading land where the spec says.
- [ ] 4.3 Cerbo links and wikilinks: a Lezer inline extension for `[[…]]`, resolved and broken styling from the object list (redrawn via `StateEffect`), Ctrl/Cmd-click opening with autosave first. Verify: e2e for a resolved link, a broken link and opening a link.
- [ ] 4.4 Mention extension and styling. Verify: e2e shows `Berlin` styled for `[Berlin]{schema:Place}` away from the caret.
- [ ] 4.5 Image block widget (attachment, `https`, not downloaded) with a shared resolver. Verify: e2e shows the attachment image below its line, with the caret on and off the line.
- [ ] 4.6 Task-box widget toggling `[ ]` and `[x]` without moving the caret. Verify: e2e ticks a task and the saved `page.md` changes by one character.
- [ ] 4.7 Table block widget rendered by the D5 renderer while the caret is outside it. Verify: e2e shows a grid without `|`, and markdown once the caret enters.
- [ ] 4.8 Markdown is the edited text. Verify: e2e opens the fixture page in Write mode, walks the caret through it and leaves, and `page.md` is unchanged and not saved; editing one word changes only that word.

## 5. Phone and Android

- [ ] 5.1 Phone e2e for Write mode: hidden and revealed syntax, pickers reachable with `expectOnScreen()`, caret kept above the bottom, and a long page scrolling to its end. Verify: the phone runs of the editor specs pass.
- [ ] 5.2 Build the APK and check on the Pixel 6 and 7 with Gboard: typing with suggestions and swipe, backspace next to a link and an image, the pickers, task ticking. Write the results in `design.md` (Risks). Verify: the notes are in `design.md`; any bug found gets a task here.

## 6. Remove Carta and verify

- [ ] 6.1 Remove `carta-md` and `@cartamd/*`, their CSS imports, `editor-performance.ts` leftovers and the parity test's Carta side. Regenerate `bun.lock` and `nix/bun.nix`. Verify: `grep -ri carta src e2e package.json` is empty.
- [ ] 6.2 Run the budget run of 1.1 with `CERBO_SWITCH_BUDGET=1` on the reference machine and record the numbers in `design.md`. Verify: the text is visible within 300 ms, no frame gap is over 200 ms while opening, and none is over 100 ms while leaving.
- [ ] 6.3 Quality gates: `bun run check`, vitest, `cargo test`, `nix build .#cerboid -o result-cerboid && nix build .#cerbo-desktop`, and the full e2e suite. Verify: all pass.
