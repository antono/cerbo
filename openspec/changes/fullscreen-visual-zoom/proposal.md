## Why

Pictures and mermaid diagrams in a page are drawn at the width of the text column. A wide diagram or a screenshot with small text cannot be read there, and there is no way to look closer: the preview and the agent's messages show them at one fixed size, and the image attachment viewer only switches between Fit and 100%.

## What Changes

- A click on a picture or a drawn mermaid diagram in a page's preview or in an agent message opens it in a fullscreen viewer over the whole window.
- The fullscreen viewer zooms with the mouse wheel and with a two-finger pinch, toward the pointer; dragging pans; buttons zoom in, zoom out, fit to the screen and show at 100%; Esc, the close button or a click on the empty backdrop closes it.
- A diagram stays a vector drawing while zoomed, so it stays sharp.
- The image attachment viewer opens the same fullscreen viewer: a click on the picture or its fullscreen button. Its Fit / 100% button stays.
- A picture inside a link is not opened: the click still follows the link.

## Capabilities

### New Capabilities
- `visual-zoom`: the fullscreen viewer for pictures and diagrams, where it opens from and how it zooms, pans and closes.

### Modified Capabilities
<!-- none -->

## Impact

- Frontend: a new `ZoomViewer` overlay and a `zoomable` action (`src/lib/zoom/`), used by `PageEditor.svelte` (preview), `agent/AgentMarkdown.svelte` and `viewers/image/ImageViewer.svelte`; mounted once in the app's root page.
- Tests: vitest for the zoom maths, e2e on desktop and phone sizes.
- No backend, CLI or vault format change.
