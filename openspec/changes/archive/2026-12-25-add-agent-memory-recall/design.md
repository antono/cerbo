# Design

## Context

See proposal.md. `read_page` is the MCP tool over `Call::PageRead`, answered
by `ops::page_read` in cerboid. Backlinks come from the semantic index
(`semantic::backlinks`), which is updated after writes, not during them.

## Goals / Non-Goals

**Goals:** recall is exact (explicit links only), cheap, and current.

**Non-Goals:** see proposal.md, Non-goals. No new tool, no change to the
desktop page view.

## Decisions

```
read_page(P) ──► ops::page_read
                   ├─ page text + meta (as today)
                   └─ memories: scan Memory objects' page.md for cerbo:///P
```

**D1. Scan memory files, not the index.** The Memory objects are few (the
session index is capped at 200 lines) and their bodies short, so reading each
`page.md` and extracting its `cerbo:///` links with the same parser the
annotations use costs little and is always current (spec: Recall reflects
the files). Alternative: `semantic::backlinks` filtered by type; rejected
because a memory written seconds ago may not be indexed yet, which is
exactly when the agent reads the page again.

**D2. Summary only.** Uuid, title, description and kind keep the answer small;
the agent calls `memory_read` for a body when it needs one.

**D4. Same field for other objects.** `database_read`, `view_get` and
`ontology_types` add `memories` the same way, keyed by the object's uuid; for
`ontology_types` that is the vault ontology object of the prefix, and a
prefix without one (a built-in vocabulary not held in the vault) gets `[]`.
The built-in default view has no object of its own and gets `[]` unless a
memory links to its uuid.

**D3. Field on the existing answer.** `memories` is added to the JSON of
`page_read`; the desktop ignores fields it does not know. No new RPC call.

## Risks / Trade-offs

- [Many memories make every `read_page` slower] → linear in memory count;
  at 137 short memories this is well under the cost of the page read itself;
  if it grows, switch to the index (D1 alternative) without changing the spec.
- [Agents forget to link memories to pages] → the `memory` guide topic and
  the `memory_write` description ask for the link.
