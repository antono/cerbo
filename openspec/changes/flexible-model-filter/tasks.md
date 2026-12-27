# Tasks

- [x] 1.1 Replace substring filtering in `src/lib/agent/choices.ts` with tokenized, order-independent matching (exact word, prefix, substring, joined words, fuzzy subsequence) with per-word best-tier filtering and relevance ordering
- [x] 1.2 Add unit tests in `src/lib/agent/choices.test.ts` for `go deepseek`, `deeps go`, typos, prefixes, joined tokens and other services
- [x] 2.1 Extend `e2e/specs/vault/agent-model-choice.e2e.ts` with provider/model options and desktop + phone filter checks
- [ ] 2.2 Run `bunx vitest run src/lib/agent/choices.test.ts`, the e2e spec and deploy via the-flake
