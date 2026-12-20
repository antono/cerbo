## 1. Daemon

- [x] 1.1 `SessionEventBody::Usage`; cerboid maps `usage_update` (with `_meta` parts). Verify: unit tests
- [x] 1.2 Agilo: usage from the API (`stream_options.include_usage`, a retry without it), `context_length`, spent and estimated parts in a `usage_update`. Verify: unit tests
- [x] 1.3 Fake agent `usage` step. Verify: builds

## 2. Panel

- [x] 2.1 `usage` in the session view; `ContextPill.svelte` with its summary in the header. Verify: vitest, `bun run check`
- [x] 2.2 e2e desktop and phone: no pill before a report, the percentage, nearly full, the summary's parts. Verify: the spec passes
