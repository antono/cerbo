## Why

A page picked with `@` in the agent composer vanishes from the text and becomes a context chip, and the agent gets the whole page as an attached file. The person cannot say where in the sentence the page belongs ("compare @A with @B"), and the agent gets text it may not need. The sent message does not show the page where it was named either.

## What Changes

- Choosing a page from the `@` list puts it into the message text, where the `@query` was, as a pill with the page's title. The pill is one unit: Backspace removes it whole, the caret cannot enter it.
- The message is sent as text in which each pill is a Markdown link `[Title](cerbo:///<uuid>)`. A mention no longer adds a context entry, and the page's text is not embedded in the prompt: the agent reads the page with its tools when it needs it.
- The sent message (and a queued one) shows each such link as a pill with the title; clicking it opens the page.
- The composer field becomes a `contenteditable` element instead of a `<textarea>`, keeping Enter to send, Shift+Enter for a new line, paste as plain text, growth to four lines and then scrolling.
- The agent's instructions (MCP server summary) say that a `[title](cerbo:///<uuid>)` in the person's message names an object of the vault.
- Context chips added from the tree, from a selection or from the page's text stay as they are.

## Capabilities

### Modified Capabilities
- `desktop-agent-panel`: the "Composer" requirement: `@` inserts a page link pill into the text instead of a context chip; sent messages show such links as pills.

## Impact

- Frontend: `src/lib/agent/AgentComposer.svelte`, `src/lib/agent/composer.ts` (mention parsing and serialising), a new `src/lib/agent/MessageText.svelte` for sent and queued messages, `src/lib/agent/AgentFeed.svelte` (user message text).
- Daemon: `cerboid/src/mcp/guide.rs` (one sentence in the summary). The prompt format does not change: links are part of the text.
- e2e: composer helpers in `e2e/specs/vault/*agent*.e2e.ts` move from `setValue`/`getValue` on a textarea to the editable field; new mention tests on desktop and phone.
- No vault format, CLI or session store change: stored messages keep their text with the links in it.
