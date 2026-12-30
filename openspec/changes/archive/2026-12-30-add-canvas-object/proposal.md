# Proposal

## Why

Cerbo has no way to lay notes out in space: a map of a project, a mind map
or a board of ideas linked by arrows has to live outside the vault, where
it never shows up in backlinks or SPARQL. Obsidian vaults that people import
often hold such boards as `.canvas` files, and the import skips them today.
JSON Canvas is an open MIT format, and Svelte Flow is an MIT board editor
built for Svelte 5, so a board can be a real vault object without React or
a licence.

## What Changes

- A new object type, **Canvas**: `vault/<uuid>/canvas.json` in JSON Canvas
  1.0, with `meta.ttl` like every object. Cards are text, a vault object
  (`file: cerbo:///<uuid>`), a web link, or a group; cards and edges may have
  a colour.
- The canvas joins the knowledge graph: it cites every object on it and
  every `cerbo:` link in its text cards, so it appears in their backlinks;
  an edge between two object cards whose label is a known CURIE
  (`schema:author`) becomes that triple in the index.
- A desktop viewer and editor on Svelte Flow: pan, zoom, add text, object
  and link cards, move and resize cards, edit text, draw, label and delete
  edges. Groups and colours are drawn but not yet created or changed.
  It works on a phone.
- New ▸ Canvas everywhere objects are created.
- `canvas.json` is committed as text, kept in one canonical form, and git
  sync merges it card by card and edge by edge.
- MCP tools `canvas_list`, `canvas_read`, `canvas_create` and `canvas_edit`,
  judged like every other write; `page_delete` moves a canvas to the trash.
- `cerbo import-vault` imports Obsidian `.canvas` files as canvases instead
  of skipping them, rewriting file paths and wikilinks to `cerbo:///` links.

## Capabilities

### New Capabilities

- `canvas-object`: how a canvas is stored, its canonical form, its links and
  triples in the graph, and how it is committed and merged in git.
- `canvas-editor`: the desktop viewer and editor of a canvas, on desktop and
  phone.
- `agent-canvas-tools`: the MCP tools and daemon calls by which an agent
  lists, reads, creates and edits canvases.
- `canvas-import`: turning Obsidian `.canvas` files into canvases in
  `cerbo import-vault`.

### Modified Capabilities

- `object-types`: seven types, Canvas among them, diffable with
  `canvas.json`.
- `object-creation`: Canvas becomes an object kind of the New menu.

## Non-goals

- Creating groups and changing colours in the editor (they are kept and
  shown).
- Freehand drawing (a separate Sketch type, later).
- Exporting a canvas back to an Obsidian `.canvas` file.
- `cerbo canvas …` commands in the command line tool.
- Full-text search inside card text.
- Mermaid preview in the page editor.

## Impact

- `core`: type table, `canvas` module (read, write, canonical form, edits,
  3-way merge, links and triples), git attributes and sync, LFS path rule,
  `vault_import` (Obsidian dialect, plan, writer), daemon `Call` variants.
- `cerboid`: dispatch, approval summaries and MCP tools; guides and skill
  files.
- `src-tauri`: canvas read and save commands.
- Frontend: `@xyflow/svelte` dependency (and `nix/bun.nix`), Canvas object
  kind and viewer, phone layout.
- `cli/man/cerbo.md`: `import-vault` and the MCP tool list.
- Tests: core unit tests, MCP end to end, desktop and phone e2e.
