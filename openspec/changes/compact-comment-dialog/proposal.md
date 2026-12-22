# Proposal

## Why

The comment dialog for the agent is tall and clunky: a big header, a
two-row input that grows to four lines, and a footer with two full-size
buttons. OpenCode and Claude show it as one compact card with the input and
a small send button.

## What Changes

- One compact card: the source line, the quoted passage, then the input row.
- Enter sends the comment, Shift+Enter adds a line.
- A small send button (and a small Cancel) instead of the footer buttons.
- The quoted passage scrolls inside a short preview, so a long quote never
  pushes the input off screen.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-agent-panel`: the comment dialog's layout and keys.

## Impact

- `src/lib/agent/CommentDialog.svelte`
- `e2e/specs/vault/agent-panel.e2e.ts` (the comment dialog scenarios)

## Non-goals

- The selection bubble or the context pills.
- How a quote reaches the agent chat.
