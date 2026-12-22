## 1. Fix

- [x] 1.1 `attachTaskListClickHandler` (`src/lib/wikilink-plugin.ts`): drop the click handler on the whole item that forwarded every click to the checkbox; the checkbox's own `change` handler stays (click and Space)

## 2. Tests

- [x] 2.1 e2e (desktop and phone, `e2e/specs/vault/preview-rendering.e2e.ts`): a click on a task's text and on the empty part of its line leaves the task and page.md unchanged; a click on the checkbox still toggles it
- [x] 2.2 vitest, `bun run check`, build and the touched e2e specs pass
