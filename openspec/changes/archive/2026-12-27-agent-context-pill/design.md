# Design: A pill with the agent's context use

## Context

ACP's `usage_update` (`used`, `size`, `cost {amount, currency}`) is sent by
the Claude adapter after each assistant message and result; cerboid drops it
today (`SessionUpdate::Other`). Agilo talks to an OpenAI-style API, which
gives `usage {prompt_tokens, completion_tokens}` (in the last streamed chunk
with `stream_options.include_usage`); OpenRouter's model list gives
`context_length`.

## Decisions

- **D1 One event.** `SessionEventBody::Usage { used, size?, cost_usd?, spent?,
  parts[], estimated }`, written to the session log, so a reopened session
  shows its last use. `parts` and `spent` come from the update's `_meta`
  (`cerbo/parts`, `cerbo/spent`, `cerbo/estimated`), which only Agilo sends.
- **D2 Agilo's numbers.** `used` = the last answer's prompt + completion
  tokens (what the next request starts from); `spent` = their sum over the
  session; `size` = the model's `context_length` when listed. Parts are
  estimated at 4 characters a token (the system prompt, the tool
  definitions, the messages), marked `estimated`. Without `usage` from the
  API, `used` is the estimate.
- **D3 The pill** sits in the panel header next to the session buttons;
  levels `ok` < 70% ≤ `filling` < 90% ≤ `full`. The summary is the
  shadcn-svelte Popover (z-index above the phone sheet).
- **D4 The summary** is `ContextSummary.svelte`, drawn in the OpenCode v2
  context panel's language: a ring gauge of use coloured by level, a
  proportional bar of the window (parts in their `--ctx-*` colour, what they
  miss as "Other", the rest free), compact stat tiles for what the session
  spent and cost, and a ledger of the parts with dots, mini bars, tokens and
  shares. Colours come from `partTone(label)` (known labels have their hue,
  the rest hash into the cycle), so a part keeps its colour. The summary is
  pure of the popover so the catalog shows both an agent with parts and one
  that reports only the total.

## Risks / Trade-offs

- An API that rejects `stream_options` would fail every request: OpenAI,
  OpenRouter, Ollama and llama.cpp take it; a 400 naming `stream_options` is
  retried once without it.
