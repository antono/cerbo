## Why

In a page's preview a click anywhere on a task list item — its text or the empty space after it — ticks or unticks the task. A person who clicks the text to select it, or just to look closer, changes the page by accident, and a double click on the text (which enters write mode) toggles it twice.

## What Changes

- In the page preview a task flips only on a click on its checkbox (or the keyboard on the focused checkbox, Space). A click on the item's text or the rest of its line does nothing to the task: the text can be selected as anywhere else, and a double click enters write mode as on any other text.
- The write mode's task boxes already flip only on the box; they stay as they are.

## Capabilities

### New Capabilities
<!-- none -->

### Modified Capabilities
- `page-task-list-interaction`: the toggle requirement says what is not a toggle — a click on the item's text or line.

## Impact

- Frontend: `attachTaskListClickHandler` in `src/lib/wikilink-plugin.ts` no longer listens on the whole item.
- Tests: e2e in `e2e/specs/vault/preview-rendering.e2e.ts`, desktop and phone.
- No backend, CLI or vault format change.
