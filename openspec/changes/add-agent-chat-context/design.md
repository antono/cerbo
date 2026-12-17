# Design

## Context

- `AgentComposer.svelte` derives `openPage` from `panelSubject()` and sends it
  first unless its chip was removed (`messageContext` in `composer.ts`).
  `@` mentions are local `$state` of the composer.
- A context entry is `PageRef { path, title }` (`core/src/rpc/mod.rs`), sent
  in `session_send` and stored in the `user_message` event. cerboid's
  `build_prompt` embeds the page (or links it) and drops a `path` that is not
  a page UUID.
- The tree's row menu is built by `objectRowMenu` (`tree-menu.ts`) and
  `viewMenuItems` (`PageList.svelte`) and drawn by `RowMenu.svelte`.
- The note is a Carta editor: a `<textarea>` while editing and rendered HTML
  in the preview; the agent feed is rendered HTML.

## Decisions

### D1. One shared context list

The chips move out of the composer into `agentContext` (a small
`$state` module in `src/lib/agent/context.svelte.ts`): `add(ref)`,
`remove(key)`, `clear()`, `items`. The composer, the tree menu and the
selection menu all use it, so a chip added while the Agent tab is hidden is
there when it opens. Entries are keyed by page path for pages and by
`path + quote` for quotes; adding a duplicate is a no-op.

### D2. Quote on `PageRef`, not a new type

`PageRef` gets `quote: Option<String>` (`serde(default,
skip_serializing_if = "Option::is_none")`), so old events and old clients
still parse. A quote from a page has the page UUID in `path`; a quote from
the chat has an empty `path`. Renaming `PageRef` everywhere is not worth it:
its doc comment says it is "a page, or a passage of one".

In `build_prompt` an entry with a quote becomes one text block:

```
Quoted from "Vendor onboarding" (cerbo://<vault>/<uuid>):
> line one
> line two
```

or `Quoted from the agent chat:` when `path` is empty. The page itself is not
embedded or linked for a quote: the person chose the passage, and the IRI lets
the agent read more with its tools. An entry with neither a page UUID nor a
quote is still left out. The resume transcript shows quotes the same way.

A quote is capped at 20 000 characters in the UI (chip says "(cut)"), so a
select-all of a huge page does not flood the prompt.

### D3. Selection menu

One `contextmenu` listener in the layout. It looks for the closest
`[data-quote-source]` ancestor of the target: `page` (editor and preview of
`PageEditor`, with `data-page` and `data-title`) or `chat` (the agent feed).
The selected text is the textarea's `selectionStart..selectionEnd` when the
target is a textarea, else `window.getSelection()` if it lies inside that
container. With non-blank text it prevents the native menu and opens
`RowMenu` with **Add to chat context**; with none, the native menu stays.
The text is read when the menu opens, because clicking the item may clear
the selection.

### D4. Tree menu

`objectRowMenu` gets an `addToContext` action placed after Open; the view
menu gets the same entry for page rows. Folders do not get it (they are not
objects). Any object kind can be added: the agent receives its IRI and reads
it with its tools; cerboid's `read_page` already returns nothing for a
non-page, so it falls back to a link.

### D5. Revealing the panel

`agentContext.add` calls `selectRightPanelTab('agent')` and
`showPanelNow('right')`, then asks the composer to focus (a counter the
composer watches). On a phone the right panel is an overlay; opening it is
what the person expects after choosing the entry.

## Risks

- Android long press: WebView fires `contextmenu` on a long press over
  selected text, so the same menu works; this cannot be checked in WebKitGTK
  e2e (see memory on Pixel phones) and is listed for a manual check.
