## 1. Mention text

- [x] 1.1 `parseMentions(text)` and `mentionLink(title, uuid)` in `src/lib/agent/composer.ts`, with escaping of `\`, `[`, `]`. Verify: vitest `src/lib/agent/composer.test.ts`
- [x] 1.2 `readField(root)` / `writeField(root, text)` (DOM ↔ string) in `src/lib/agent/composer-field.ts`. Verify: vitest with jsdom/happy-dom

## 2. Composer

- [x] 2.1 `AgentComposer.svelte`: the field becomes `contenteditable` (Enter, Shift+Enter, paste as text, placeholder, four-line growth). Verify: svelte-check
- [x] 2.2 `@` detection on the caret's text node; choosing a page inserts a pill and a space, adds no context. Verify: e2e
- [x] 2.3 Cancel brings queued text back into the field with its pills. Verify: e2e

## 3. Sent messages

- [x] 3.1 `MessageText.svelte`: text with `cerbo:///` links as pills that open the object; used for user messages and queued ones. Verify: e2e

## 4. Agent

- [x] 4.1 MCP summary in `cerboid/src/mcp/guide.rs`: a `[title](cerbo:///<uuid>)` in the person's message names a vault object. Verify: `cargo test -p cerboid guide`

## 5. Tests

- [x] 5.1 Replace textarea `setValue`/`getValue` in agent e2e specs with field helpers. Verify: agent e2e specs pass
- [x] 5.2 e2e: mention → pill in field, Backspace removes it, sent text holds the link (fake agent / Agilo mock), sent pill opens the page; phone run with `expectOnScreen` on the mention list and pill. Verify: e2e on desktop and phone
