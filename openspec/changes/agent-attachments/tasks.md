## 1. Protocol

- [x] 1.1 `MessageFile` and `AttachmentInfo` in `core/src/rpc`; `Call::SessionSend.attachments`, `UserMessage.attachments`; limits as constants. Verify: unit tests (old JSON still parses)

## 2. Daemon

- [x] 2.1 Store: the session's files directory, write a file (safe name, 0600), remove with the session. Verify: unit tests
- [x] 2.2 `send`: check limits, store the files, record them in the event, build the blocks by capability (D3); transcript names attachments. Verify: unit tests
- [x] 2.3 Sandbox: bind the files directory read-only; create it at session start. Verify: unit test of `bwrap_args`, `sandbox_bwrap` test
- [x] 2.4 Fake agent: `echo` also reports the non-text blocks it got. Verify: `cerboid/tests/sessions.rs` cases for image/no-image/text/PDF/over the limit/delete

## 3. Agilo

- [x] 3.1 `ModelInfo.images` from `architecture.input_modalities`. Verify: unit test
- [x] 3.2 Declare `image`; user message as content parts or text lines (D4); the retry on 4xx; string readers of `content` (summary, compaction, estimate). Verify: unit tests, `cerboid/tests/agilo.rs`

## 4. Desktop

- [x] 4.1 Tauri: `session_send` takes attachments; a command reads dropped paths within the limits. Verify: builds
- [x] 4.2 `src/lib/agent/attachments.ts`: limits, sizes, kinds, base64; queue and store carry attachments. Verify: vitest
- [x] 4.3 Composer: paste, drop (native and DOM), paperclip, chips, the limit message, Cancel restores. Verify: `bun run check` (the composer is not in the catalog; looked at in the e2e window)
- [x] 4.4 Feed: a sent message shows its attachment chips. Verify: vitest for `feed.ts`

## 5. e2e

- [x] 5.1 Desktop: paste a picture, drop a file, choose a file, send only an attachment, remove, too large, an agent with and without `image`. Verify: the spec passes
- [x] 5.2 Phone: the attach button and chips on screen, choose and send. Verify: the spec passes

## 6. Gates

- [x] 6.1 `cargo test` for core and cerboid, `bun run check`, vitest, `nix build .#cerbo .#cerbo-desktop`
