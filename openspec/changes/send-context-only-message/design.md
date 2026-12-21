## Context

`canSend(text)` gates both the Send button and Enter. `build_prompt` in
cerboid always pushes the text as the first person block.

## Decisions

- `canSend(text, contextCount)`: some text, or at least one context entry.
  Whitespace alone still does not count as text.
- `build_prompt` skips the text block when the text is blank, so the agent
  does not get an empty text block before the quote.
- The feed and the queue keep showing the message's context; an empty text
  paragraph is not drawn. A waiting message without text is labelled by its
  first context entry.

## Risks / Trade-offs

- An agent that needs a text block first gets a quote block first; ACP allows
  any mix of blocks, so none is expected.
