# Design

## Context

`CommentDialog.svelte` is a shadcn `Dialog` with a header, a blockquote, a
2-row `Textarea` growing to 4 lines, and a footer with two `Button`s. The
e2e suite names `comment-dialog`, `comment-input`, `comment-add` and
`comment-cancel`, so those test ids stay.

## Goals / Non-Goals

**Goals:** a compact card, Enter to send, a small send button.

**Non-Goals:** changing what a quote carries or where it is stored.

## Decisions

### D1: Input row instead of a footer

The textarea and the send button share one row (`flex`, input `flex: 1`),
with a small ghost Cancel beside it. The send button is `size="icon-sm"`
with an `ArrowUp` icon and the accessible name "Add to chat context"; it
keeps `data-testid="comment-add"`.

### D2: Enter sends, Shift+Enter breaks the line

`onkeydown` on the textarea: Enter without Shift calls `add()` and prevents
the default; Shift+Enter is left to the browser. This matches the chat
composers of OpenCode and Claude.

### D3: A short quote preview

The blockquote caps at 6rem and scrolls, with a 2px border instead of 3px.
The source line replaces the dialog header, so no title row is drawn.

## Risks / Trade-offs

- [Removing the header loses the title] → the source line and the placeholder carry the meaning; the dialog is still labelled by its content.
- [Enter sending surprises someone writing a long comment] → the placeholder says "(Enter sends)", and Shift+Enter is the line break.
