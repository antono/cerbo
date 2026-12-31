# Design: Thinking joins the tool group

## Context

`groupFeed` folds consecutive `tool` items into one entry; any other item,
a `thought` included, ends the run. `AgentFeed` draws a thought as a
`<details>` of its own.

## Decisions

- **D1 A group holds steps.** `ToolGroupEntry.steps` is a list of tool and
  thought items in feed order. The key stays the first step's key, so the
  group and its open state survive new steps.
- **D2 The line counts calls, not thoughts.** `toolGroupSummary(steps,
  thinking)` ignores thoughts for the count and the failures. Without any
  call the text is "Thinking" and the icon a still brain, not a check.
- **D3 Thinking now.** Thought events carry no status. A thought is running
  when a turn runs and the thought is the newest item of the feed. The line
  then shows the spinner and "Thinking · 3 calls", unless a call runs, whose
  name wins.
- **D4 One frame for both rows.** `StepRow` draws the line (chevron, icon,
  name, preview, state) and the opened body; `ToolRow` and `ThoughtRow` fill
  it, so they cannot drift apart. `ToolGroup` keeps the open step by its feed
  key, one at a time.
- **D5 A lone thought opens at once.** When a group is one thought, opening
  the group opens the thought too: its row alone would say nothing new.

## Risks / Trade-offs

- A thought between two calls takes one more tap to read. That is what was
  asked for; the row's preview shows its first line.
