# Tasks

## 1. Protocol and daemon

- [x] 1.1 `PageRef.quote: Option<String>` (serde default, skipped when none); update `rpc` round-trip tests with and without a quote
- [x] 1.2 `build_prompt`: a quoted entry becomes one text block with source title and IRI, or the agent chat; non-UUID entries without a quote are still dropped; verify with cerboid unit tests
- [x] 1.3 Resume transcript shows quotes; verify with a transcript test

## 2. Composer context

- [x] 2.1 `PageRef.quote?` in `types.ts`; `agentContext` store (`context.svelte.ts`) with add/remove/clear, dedupe, quote cap, reveal + focus request; unit tests
- [x] 2.2 Composer: drop the open-page chip and `messageContext`'s open page; chips from `agentContext` (quote chips show a short quote and its source); cancel restores queued context into the store; update composer/queue tests
- [x] 2.3 Feed shows quote chips on sent user messages

## 3. Adding context

- [x] 3.1 Tree: Add to chat context in `objectRowMenu` and in the view menu for page rows; update `tree-menu` tests
- [x] 3.2 Selection menu: `data-quote-source` on the page editor/preview and the agent feed; layout `contextmenu` listener reading textarea or DOM selection; `RowMenu` with Add to chat context

## 4. e2e

- [x] 4.1 Desktop: no context by default; add a page from the tree; quote a selection from the preview and from the editor textarea; quote the agent's answer; the sent message carries them
- [x] 4.2 Phone: same through `asPhone()`, with `expectOnScreen()` for the menu entry, chips and send button
