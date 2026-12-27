# Design

## Context

See `proposal.md`. `ModelChoice.svelte` and `AgentDefaultsControl.svelte` call
`filterOptions` from `src/lib/agent/choices.ts` for the session and default
model pickers (and `TermPicker.svelte` reuses the same helper for ontology
terms). Today it only checks whether the lowercased query appears as one
substring of `label`, `value` or `hint`.

OpenCode's model list labels are like `OpenCode Go / DeepSeek V4.1 Flash` with
the id as the hint (`opencode-go/deepseek-v4.1-flash`). Either field alone may
hold the service or the model family.

## Goals / Non-Goals

**Goals:**

- `go deepseek`, `deeps go`, `go deeps` and `deepsek go` all lead with
  `opencode-go/deepseek-v4.1-flash`.
- Other providers work the same way: `router deep` finds OpenRouter DeepSeek,
  `go claude` finds OpenCode Go Claude, `gpt5` finds `openai/gpt-5`.
- Relevance order: exact word matches beat prefixes, prefixes beat substrings,
  substrings beat fuzzy subsequences; ties keep the list's order.

**Non-Goals:**

- Pinyin/transliteration or NLP synonyms; this is a deterministic, cheap
  client-side matcher.

## Decisions

### D1: Tokenize both sides, not substring the whole query

Normalize with NFKD, strip combining marks and lowercase; split on runs of
non-letter/non-digit Unicode characters (`/`, `-`, `.`, space, `_`, ...). The
query's words are ANDed, each checked independently against all option words;
the concatenated words are also checked so `gpt5` finds `gpt-5`.

### D2: Per-word best tier across the candidate pool

For each query word compute the best score any option achieves (4 exact word,
3 word prefix, 2 substring/joined words, 1 fuzzy subsequence, 0 none). An
option qualifies only if its score for every query word is at least that
word's best tier. That makes `go` match the `go` word of `opencode-go`
without also pulling in every `google`/`google-vertex` option, while still
allowing prefix or fuzzy matching when no exact/prefix candidate exists.
If any query word matches nowhere, no option is returned.

### D3: Score and sort

Sum the per-word tiers, with bonuses for an exact whole label/id and for the
option's joined words containing the joined query; sort descending with the
original index as tiebreaker. The list stays stable when the query is empty.

## Risks / Trade-offs

- [Tightest-tier pruning can hide a substring match when another option has
  an exact word] → This is deliberate relevance: the exact service word is
  what the person typed; a substring match from another provider is noise.
- [Fuzzy subsequence can match loosely] → It is the lowest tier and only
  applies when no stronger match exists for that word; ranking keeps exact
  matches first.
