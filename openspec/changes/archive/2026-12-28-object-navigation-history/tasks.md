## 1. History

- [x] 1.1 `pushHistory` in `stores.svelte.ts`, used by `openPage` and by `openCerboObject` for viewer targets
- [x] 1.2 `goBack`/`goForward` reopen a step by kind and skip objects no longer in the vault
- [x] 1.3 `nav.back`/`nav.forward` offered whenever a step lies in that direction

## 2. Tests

- [x] 2.1 Unit tests for the history walk (push, trim, skip)
- [x] 2.2 e2e in `canvas-viewer.e2e.ts`: page → canvas → back → forward, on desktop and on a phone
- [x] 2.3 `bun run check`, vitest, `page-navigation` and `canvas-viewer` e2e pass
