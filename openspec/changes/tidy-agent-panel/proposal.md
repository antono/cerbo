# A tidier right panel in the native desktop

## Why

The tabs of the right panel stood in a second row under its title, away from
the close button. In the agent's message field the buttons stuck to the bottom
edge as soon as the text was larger than usual, and the send icon looked like
an upload.

## What Changes

- The tabs stand in the header bar, in line with the close button. The title of
  the chosen tab and that tab's own buttons are in the row below.
- The buttons of the message field stand in the middle of a line of text at any
  text size, with the same gap above, below and at the end.
- Sending has a paper plane in a round button, as in GNOME's chat programs.
- The right panel is at least 320 px wide, to have room for the tabs.

## Capabilities

### Modified Capabilities

- `desktop-right-panel`: where the tabs and the title are.
- `desktop-agent-panel`: how the message field is laid out.

## Impact

`desktop/shell`, `desktop/agent`, `desktop/base` (one icon) and their e2e tests.
