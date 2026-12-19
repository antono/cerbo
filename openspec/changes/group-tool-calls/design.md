# Design: Tool calls folded into one line

## Context

`feed.ts` turns session events into `FeedItem`s; tool calls are `kind:
'tool'` items, updated in place by `tool_update`. `AgentFeed.svelte` draws
each item; `ToolRow.svelte` draws a tool call with its own `open` state.

## Goals / Non-Goals

Goals: a turn's tool calls take one line; details stay one tap away.
Non-goals: new tool details, hiding calls, grouping across other items.

## Decisions

- **D1 Grouping in a pure function.** `groupFeed(items)` returns the feed with
  each run of consecutive tool items replaced by `{kind: 'tools', key,
  tools}`; the key is the first call's key, so the group (and its open state)
  survives new calls joining it, as Svelte keys the `#each` by it.
  `toolGroupSummary(tools)` gives the line: running (and the running call's
  label), the count and the failures. Both are unit tested.
- **D2 Accordion state in the group.** `ToolGroup` holds `openId`; `ToolRow`
  gets `open` and `onToggle` instead of its own state, so opening one call
  closes the other.
- **D3 Brain spinner.** An inline SVG with lucide's `Brain` paths drawn
  twice: a faint base, and on top the same paths with `pathLength="20"` and
  `stroke-dasharray="3 17"` whose `stroke-dashoffset` is animated in CSS, so
  short bright dashes run along every line of the brain, like signals.
  `pathLength` makes the dash the same on short and long paths. Under
  `prefers-reduced-motion: reduce` the dashes stand still and the brain
  pulses its opacity instead.

```
closed:   [🧠~] Reading "Vendor onboarding" · 3 calls            ›
done:     [✓] 7 tool calls · 1 failed                           ›
open:     [✓] 7 tool calls · 1 failed                           ⌄
            › 📄 Read page   Vendor onboarding                  ✓
            ⌄ 🔍 Search      "137"                              ✓
               Tool … Call … Input … Output …
            › ✏ Edit page   Index                              ✗
```

## Risks / Trade-offs

- A failed call hides inside a closed group. Mitigation: the line says how
  many failed and shows a cross.
- Approvals still interrupt a group (they need an answer, so they stay
  visible).

## Sources

- [MDN: pathLength](https://developer.mozilla.org/en-US/docs/Web/SVG/Reference/Attribute/pathLength)
- [MDN: stroke-dashoffset](https://developer.mozilla.org/en-US/docs/Web/SVG/Reference/Attribute/stroke-dashoffset)
- [MDN: prefers-reduced-motion](https://developer.mozilla.org/en-US/docs/Web/CSS/@media/prefers-reduced-motion)
- [Lucide Brain icon](https://lucide.dev/icons/brain)
