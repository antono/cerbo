## Context

The composer is a `<textarea>` bound to a string. `@` detection (`detectMention`) works on that string and the caret offset; `applyMention` removes the `@query` and the page goes to `agentContext` as a chip. cerboid's `build_prompt` turns a page entry into an embedded resource (the page's text) or a resource link. Sent messages show their text as plain text and the context as a list below.

## Goals / Non-Goals

**Goals:** a page named with `@` stays in the sentence as a pill while typing and after sending; the agent gets a link, not the page's text.

**Non-Goals:** mentions of other object types (databases, views): the `@` list offers pages today and keeps doing so. Rich text in the composer (bold, lists): it stays plain text. Changing context chips from the tree or selections.

## Decisions

### D1. The message stays a string; pills are a view of `[Title](cerbo:///<uuid>)`

The composer's model, the queue, `restoreDraft`, the session store and the daemon keep a plain string. A pill is the Markdown link `[Title](cerbo:///<uuid>)`; `parseMentions(text)` splits a string into text and link segments, `mentionLink(title, uuid)` writes one (escaping `\`, `[` and `]` in the title). Agents already read and write this link form (MCP summary, Agilo prompt), so no new prompt block is needed. Alternative: send mentions as separate context entries with positions — rejected, it changes the daemon protocol and the store for no gain.

### D2. A `contenteditable` field

A textarea cannot hold a pill. The field is a `<div contenteditable="true" role="textbox" aria-multiline="true">` with `white-space: pre-wrap`. Its DOM holds text nodes, `<br>` for line breaks and pills: `<span contenteditable="false" data-uuid data-title class="pill">`. `readField(root)` serialises the DOM to the string (text as is, `<br>` and block boundaries as `\n`, a pill as its link); `writeField(root, text)` renders a string back (used after Cancel brings queued text back, and on clearing). The field is the source of truth while typing; the string is read from it on `input`.

- Enter sends; Shift+Enter inserts a `<br>` (with a trailing `<br>` when it is the last node, so the new empty line shows).
- Paste and drop insert `text/plain` only.
- `@` detection runs on the text node holding the caret: the `@query` never spans a pill, so `detectMention(node.data, offset)` is enough.
- Choosing a page replaces the `@query` in that text node with the pill and a following space, and puts the caret after the space.
- Growth: the same CSS `max-height: calc(4lh + …)` with `overflow-y: auto`; a div grows on its own, so `fitToContent` is not needed.
- Placeholder via `:empty::before` with the text in `data-placeholder`.

### D3. The sent message renders links as pills

`MessageText.svelte` takes a string and renders `parseMentions` segments: text as text, links as a `<button class="pill">` with the title that opens the object with `openCerboObjectIn`. It is used for the user message text in the feed and for queued messages. Only `cerbo:///` links become pills; other Markdown stays as typed.

### D4. Mentions do not reach `agentContext`

`chooseMention` no longer calls `agentContext.restore`. The prompt carries the link in its text; `build_prompt` is unchanged. The MCP summary gains one sentence: a `[title](cerbo:///<uuid>)` in the person's message names a vault object, to be read with the tools when needed.

## Risks / Trade-offs

- [Android IME and `contenteditable`] Gboard composition around a non-editable span can misbehave → the phone e2e covers typing, choosing and deleting a pill; the Pixel is checked by hand before release.
- [e2e helpers used `setValue`/`getValue` on the textarea] → helpers `typeInComposer`, `composerText` and `clearComposer` replace them in every agent spec.
- [A title with `]`] → escaped in `mentionLink`, unescaped in `parseMentions`; covered by unit tests.
