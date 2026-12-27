# Proposal: Flexible model search

## Why

The model picker filters with a single substring match over the label, id and
hint. A person looking for DeepSeek in the OpenCode Go service types what they
remember — "go deepseek" or "deeps go" — and gets nothing, because the words
appear in another order, the service may be in the id (`opencode-go/...`) while
the model is in the name, and a prefix like "deeps" is not a substring of
"OpenCode Go / DeepSeek V4.1 Flash" across the whole option. Typing providers
and model families in any order is the natural way to find one among hundreds.

## What Changes

- Search matches every word of the query independently anywhere in an option's
  label, id or hint, in any order, ignoring case, accents and punctuation.
- A word matches an exact word, a word prefix (`deeps` → `deepseek`), a
  substring (`router` → `openrouter`), joined words (`gpt5` → `gpt-5`), or a
  fuzzy subsequence for typos (`deepsek` → `deepseek`).
- For each query word the tightest match found among the options wins, so an
  exact service word ("go" for OpenCode Go) is not diluted by models from
  Google, and results are ordered with the best matches first.

## Non-goals

- No server-side model search or new RPC fields.
- No highlighting of matched text in the picker.

## Capabilities

### New Capabilities

(none)

### Modified Capabilities

- `agent-model-choice`: the searchable model list uses flexible word-based
  matching.

## Impact

- `src/lib/agent/choices.ts`: `filterOptions` with tokenized, ordered,
  prefix/substring/fuzzy matching and relevance ordering.
- `src/lib/agent/choices.test.ts`: covers service + model in either order,
  prefixes, typos, joined tokens and ordering.
- `e2e/specs/vault/agent-model-choice.e2e.ts`: desktop and phone checks for
  `deeps go` / `go deeps`.
