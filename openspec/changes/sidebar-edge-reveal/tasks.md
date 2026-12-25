# Tasks

## 1. State and layout

- [x] 1.1 Add a transient peek flag (store) and an 8px edge strip in `+layout.svelte` that sets it while the sidebar is hidden. Verify: hovering the left edge shows the sidebar.
- [x] 1.2 Clear the flag when the pointer leaves the sidebar, keep it when pinned, and hide the strip on touch screens. Verify: it hides again, and a phone build shows no strip.
- [x] 1.3 Make the peeked sidebar float over the editor (absolute, out of flow, stored width clamped, no resize handle) so the page does not reflow and the tree is visible. Verify: it shows at full width, the page keeps its width.

## 2. Test

- [x] 2.1 Add the scenarios to the sidebar e2e spec. Verify: the spec passes on desktop and phone.

## Workflow follow-up

- Archive the change after the phone e2e run.
