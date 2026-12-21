# Handoff for Claude

Notes for the next Claude session working on the Cerbo repo (`/home/antono/Code/cerbo`) and on this vault. Read `CLAUDE.md` first: never guess, ask the user; behaviour changes start as an OpenSpec change (`openspec new change <name>`).

## Vault state

- Tutorial: [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad), split into folders `1. Basic`, `2. Medium`, `3. Advanced` (number prefixes force the order in the tree; `cerbo folder order` failed because the sandbox is read-only).
- Concepts: [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9) plus 24 pages in folder `Concepts`; the tutorial links to them.
- [Index](cerbo:///6361b1e9-33c8-45e4-bdc6-7b396ce8f8c8) links to both.
- All 37 pages are annotated (154 annotations). Index rebuilt: 37 pages, 154 annotations, 306 links, 1101 triples, 0 errors. Link check: 306 links, 0 broken.
- **Nothing is committed.** Commit only when the user asks.
- The built-in agent is called **Agilo** in the docs, but the code still says `volo` (`cerbo agent volo`, `cerbo-volo`, `volo.toml`). The rename in code is not done.

## Bugs found

### 1. Blank-node collision in the RDF index (important)

Symptom: after a full rebuild SPARQL returns ~1501 `schema:SoftwareApplication` mentions for 56 real ones, words like "MCP", "Bob" or "page" come back typed as software, and most pages show unresolved types.

Cause:
- `core/src/annotations.rs` writes each page's mentions as blank nodes `_:m0`, `_:m1`… in `annotations.ttl`.
- `core/src/rdf.rs::parse` uses `oxttl::TurtleParser`, which keeps blank-node labels as written.
- `core/src/semantic/graph.rs` (`ObjectGraph::read_with` / `quads()`) puts the triples into a per-object named graph, and `OxigraphIndex::apply` / `load_all` insert them as they are. Blank nodes are store-wide in Oxigraph, so `_:m0` of every page is the same node.

Fix options:
- Remap blank nodes per object at read time to deterministic ids (e.g. derived from the object UUID + label), or skolemize them to IRIs.
- And/or write unique labels in the annotations Turtle.
- Also check `rdf::similarity` score nodes for the same problem.

Test: two pages, each with one annotation of a different type; after indexing, each mention must have exactly one type and one label.

### 2. Annotations are extracted from code

`core/src/annotations.rs:22-23`, regex `\[([^\]]+)\]\{([^}]+)\}` runs over the whole text, including fenced code, inline code and Mermaid. Syntax examples in the tutorial become unresolved annotations (1. Core Concepts ×2, 6. Annotations ×2, Annotation ×1). Skip code spans and blocks.

### 3. `cerbo:slug` is not updated on rename

Example: [10. SPARQL Queries](cerbo:///67942c2b-43a1-4b20-9445-4f2dcb658212) still has slug `5-sparql-queries`.

### 4. Desktop tree may not refresh after MCP `move_page` (unconfirmed)

The user saw no change in the tree after moves; on disk and in `cerbo folder list` the moves were correct. Reopening the vault was suggested; not verified.

## MCP gaps

- No tool to set folder order.
- `edit_page` needs the whole page text; a patch/replace tool would help.
- `host_write` to the repo root timed out (the path was not approved), so this handoff is a page instead of `handoff.md`.

## Not started (needs user approval)

Fixing bugs 1 and 2 in code and rebuilding the index.
