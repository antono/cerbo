# Design

## Context

Every object type is a row of the type table in `core/src/object.rs`
(`ObjectType`: class, label, text files, diffable), mirrored by
`ObjectKind` in `core/src/git/status.rs`. Database is the closest precedent:

- files `schema.toml` + `tables/*.csv`, read/written by `core::database` and
  `core::database_edit`;
- index triples added in `semantic::graph::ObjectTriples::read_with` (with
  the vault's `PrefixMap`), page links as index-only `schema:citation`;
- `.gitattributes` rules in `git::init::attribute_rules`, the LFS rule in
  `layout::is_lfs_path`, a structural merge hook in `git::sync` step 2
  (`merge_table_csv`), else a text conflict;
- daemon `Call::Database*` in `core/src/rpc`, MCP tools in
  `cerboid/src/mcp/mod.rs`, approval summaries in `cerboid`;
- desktop: `src-tauri/src/database.rs` commands calling core directly, a
  viewer plugin (`src/lib/viewers/database/viewer.ts`) and an object kind
  (`src/lib/object-kinds/database/kind.ts`).

The Obsidian import skips `.canvas` in `vault_import::dialect::Obsidian::skip_file`
(spec of the in-flight change `add-vault-import`, "Skipped files").

## Goals / Non-Goals

**Goals:**
- A Canvas type that any JSON Canvas 1.0 tool can read, kept losslessly.
- Canvas cards and typed edges in backlinks and SPARQL.
- Conflict-free sync of edits to different cards.
- Agents can build and change boards; Obsidian boards come in on import.

**Non-Goals:**
- Creating groups or changing colours in the editor; freehand drawing.
- Export to Obsidian `.canvas` (paths would have to be rewritten back).
- CLI `cerbo canvas …`; full-text search inside cards.

## Decisions

### D1. Format: JSON Canvas 1.0 in `canvas.json`, class `cerbo:Canvas`

[JSON Canvas 1.0](https://jsoncanvas.org/spec/1.0/) (MIT, 2024-03-11):
top-level `nodes`, `edges`; node `id, type, x, y, width, height, color?`;
`text.text`, `file.file`+`subpath?`, `link.url`, `group.label?`,
`background?`, `backgroundStyle? ∈ {cover, ratio, repeat}`; edge `id,
fromNode, fromSide?, fromEnd? (none), toNode, toSide?, toEnd? (arrow),
color?, label?`; colour `"1"`–`"6"` or hex. Node array order is z-order.

In core the node and edge are structs with the known fields plus
`#[serde(flatten)] extra: BTreeMap<String, serde_json::Value>`, so unknown
fields survive. A `file` card names a vault object as `cerbo:///<uuid>`;
any other string is kept and shown as unresolved.

Class: schema.org has no class for a board, so `cerbo:Canvas`, as Memory
uses `cerbo:AgentMemory`. Alternatives: `schema:VisualArtwork` (wrong
meaning), `schema:CreativeWork` (too broad to tell canvases apart).

### D2. Canonical form keeps array order

The research note suggested sorting by id for line merges. Sorting would
break z-order, and sync merges structurally (D4), so the order stays.
Form:

```text
{
"nodes": [
{"id":"a","type":"text","x":0,"y":0,"width":250,"height":60,"text":"Idea"},
{"id":"b","type":"file","x":300,"y":0,"width":400,"height":400,"file":"cerbo:///…"}
],
"edges": [
{"id":"e1","fromNode":"a","toNode":"b","label":"schema:about"}
]
}
```

Known keys in spec order, then extra keys by name; compact JSON per line;
trailing newline. Line diffs in history stay readable (one changed card =
one changed line).

### D3. Graph: citations and typed edges, index-only

`ObjectTriples::read_with` gains a canvas branch (like `is_database`):

```text
canvas.json ─┬─ file cards "cerbo:///X" ──────────► <canvas> schema:citation <X>
             ├─ cerbo: links in text cards ───────► <canvas> schema:citation <Y>
             └─ edge A→B, both file cards,
                label = CURIE with known prefix ──► <X_A> <expanded IRI> <X_B>
```

```mermaid
flowchart LR
  C[canvas.json] -->|file card| CIT["canvas schema:citation X"]
  C -->|cerbo: link in text| CIT
  C -->|edge with CURIE label| T["X_A predicate X_B"]
  CIT --> IDX[(index graph of the canvas)]
  T --> IDX
```

All triples sit in the canvas's named graph, so they vanish with the canvas
or on reindex. Nothing is written to `annotations.ttl` (as for page links,
spec `backlinks`). CURIE check: `prefix:local` with the prefix in the vault
`PrefixMap`; a full `http(s)://` IRI also counts. Backlinks need no change:
they already query `schema:citation`.

### D4. Structural 3-way merge

`canvas::merge_canvas(base, ours, theirs) -> Option<String>` in sync step 2,
next to `merge_table_csv`:

```text
for each id in base ∪ ours ∪ theirs (nodes, then edges):
  only added on one side          → keep
  added on both, equal            → keep; different → conflict
  removed on one, unchanged other → remove; changed other → conflict
  changed on both                 → per field: one side changed → take it;
                                    both same → take; both different → conflict
order: ours' order, then theirs-only items after their nearest preceding
       item that is in the result (else at the end)
after: any edge whose fromNode/toNode is missing → conflict
None (conflict) → text conflict as before; base absent → treat as empty
```

Unparseable sides → `None` (text conflict). Output in canonical form.

### D5. Edits: one op set for desktop and agents

`core::canvas_edit` defines `CanvasOp`:
`AddNode{node}`, `UpdateNode{id, fields}`, `RemoveNode{id}`,
`AddEdge{edge}`, `UpdateEdge{id, fields}`, `RemoveEdge{id}`.
`canvas_edit(ctx, uuid, ops)` applies all to a copy, validates (unique ids,
edges to existing nodes, required fields), and writes once or fails naming
the op index. `RemoveNode` drops its edges. Missing ids get 16 hex chars
(Obsidian's id style). `UpdateNode.fields` is a JSON object merged over the
node; `null` removes an optional field; `id`/`type` cannot change.

The MCP tool `canvas_edit` takes a list because an agent laying out a board
otherwise needs dozens of approvals; it is still one edit of one object,
judged once. Desktop saves through the same function: the editor diffs its
board against the last read and sends ops, with the version it read
(`base_version`, hash of `canvas.json`); a stale version is refused and the
editor reloads (spec "Saving"). This keeps agent and person edits on one
validated path and makes the change log readable.

### D6. Editor on Svelte Flow

[`@xyflow/svelte`](https://svelteflow.dev) 2.1.0, MIT, peer `svelte ^5.25`
(app has 5.57) — [Svelte 5 support](https://svelteflow.dev/whats-new/2025-05-14).
Custom node types `text`, `file`, `link`, `group`; group nodes as parents
(`parentId`) computed from geometry on load (a card inside a group's box),
so dragging a group drags its cards; JSON Canvas has no parent field, so
parents are only in the view model. Edges use a custom edge with a label
editor; handles on four sides map to `fromSide`/`toSide`. Colours: presets
map to app tokens (`--color-…`), hex used as is. Debounced save (≈500 ms).
Text cards render with the app's markdown renderer. Touch pan/pinch is built
into Svelte Flow. Loaded lazily by the viewer plugin, so the bundle cost
only hits when a canvas opens.

Alternatives: Excalidraw (React, freehand, poor graph value) and tldraw
(licence key needed in production) — see the vault note "Visual object
with editor".

### D7. Obsidian import

`Obsidian::skip_file` stops skipping `.canvas`. The scan classifies
`.canvas` as a canvas source; the plan assigns its uuid with every other
object, so paths resolve in one pass after the plan. The writer parses it
(invalid → attachment + report reason), rewrites `file` paths through the
same path resolver as attachments/notes, rewrites wikilinks in text cards
with the note rewriter, and writes canonical `canvas.json`. The in-flight
`add-vault-import` spec's "Skipped files" requirement loses the `.canvas`
clause.

### D8. Daemon and MCP

`Call::CanvasList/CanvasRead/CanvasCreate/CanvasEdit` in `core/src/rpc`;
create/edit classified as writes. Approval summary: "Change canvas "Map":
+2 nodes, 1 edge; ~1 node; −0". Tool names follow `mcp-tool-naming`.
Desktop calls core directly via `src-tauri/src/canvas.rs` like databases.

## Risks / Trade-offs

- [Svelte Flow node model differs from JSON Canvas] → a pure, unit-tested
  mapping module (`canvas/flow.ts`) both ways; round-trip test that a
  canvas comes back byte-identical after load/save with no edits.
- [Group membership is geometric] → recomputed on load and after a drag
  ends; only position is saved, so a wrong guess never corrupts data.
- [Big imported canvases] → Svelte Flow renders only visible nodes
  (`onlyRenderVisibleElements`).
- [CURIE labels in prose ("note: see")] → only prefixes the vault knows
  count; `note` is not one unless defined.
- [WebView on Pixel phones differs from WebKitGTK e2e] → phone e2e covers
  layout; touch gestures are checked by hand on a device.

## Migration

None: a new type. Older Cerbo versions do not know `cerbo:Canvas` and
cannot open a canvas; a synced vault should be opened with a version that
has this change on every device.
