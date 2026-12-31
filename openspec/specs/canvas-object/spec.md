# canvas-object Specification

## Purpose

A canvas is a vault object that lays cards out on a board and links them
with edges, stored as JSON Canvas 1.0 so other tools can read it, and part
of the vault's knowledge graph.

## Requirements

### Requirement: Canvas storage
A canvas SHALL be stored in `vault/<uuid>/` as `canvas.json` in JSON Canvas 1.0 (top-level `nodes` and `edges` arrays) and `meta.ttl` with the class `cerbo:Canvas`. A new canvas SHALL have no nodes and no edges.

#### Scenario: A new canvas
- **WHEN** a canvas titled "Dashin map" is created
- **THEN** its folder holds `meta.ttl` with `rdf:type cerbo:Canvas` and title "Dashin map", and `canvas.json` with empty `nodes` and `edges`

### Requirement: Card kinds
A canvas SHALL keep the four JSON Canvas node types: `text` (Markdown), `file`, `link` (a URL) and `group`, with their position, size, optional `color` and every other field they carry. A `file` card SHALL name a vault object as `cerbo:///<uuid>`, optionally with a `subpath`.

#### Scenario: Object card
- **WHEN** a note is put on a canvas
- **THEN** its card is `{"type": "file", "file": "cerbo:///<note uuid>", …}`

#### Scenario: Unknown fields kept
- **WHEN** a canvas holds a node with a field Cerbo does not know, and a card of it is moved
- **THEN** the saved node still has that field with its value

### Requirement: Valid canvas
Writing a canvas SHALL be refused when two nodes or two edges share an id, when an edge names a node that is not on the canvas, or when a node lacks its type's required fields. Reading a stored canvas that is not valid JSON Canvas SHALL report the error and SHALL NOT change the file.

#### Scenario: Edge to a missing node
- **WHEN** a write holds an edge whose `toNode` is not on the canvas
- **THEN** it is refused with an error that names the edge, and `canvas.json` is unchanged

### Requirement: Canonical file form
`canvas.json` SHALL always be written in one form: an object with `nodes` then `edges`, each node and each edge on its own line, keys in a fixed order (JSON Canvas fields first, others after by name), nodes and edges in their array order. Array order is z-order and SHALL be kept.

#### Scenario: Same canvas, same bytes
- **WHEN** the same canvas is written twice from different key orders
- **THEN** both files are byte for byte the same, with one line per node and per edge

### Requirement: Canvas links in the graph
The index SHALL record that a canvas cites every object its `file` cards name and every `cerbo:` link in its text cards, as page links are recorded, so the canvas appears in those objects' backlinks. These triples SHALL NOT be written to vault files.

#### Scenario: Canvas in backlinks
- **WHEN** a canvas has a card for the note "Dashin" and the index is updated
- **THEN** the backlinks of "Dashin" list the canvas

### Requirement: Typed edges in the graph
An edge between two `file` cards whose `label` is a CURIE with a prefix the vault knows SHALL be recorded in the index as the triple `<from object> <predicate> <to object>`. Any other edge SHALL stay only in `canvas.json`. The triple SHALL disappear from the index when the edge or the canvas is removed.

#### Scenario: Labelled edge
- **WHEN** an edge labelled `schema:author` goes from the card of note "Book" to the card of note "Ann"
- **THEN** a SPARQL query for `?b schema:author ?a` returns "Book" and "Ann"

#### Scenario: Plain label
- **WHEN** an edge is labelled "depends on"
- **THEN** no triple is recorded for it

### Requirement: Canvas files in git
In a git-backed vault `canvas.json` SHALL be committed as text, not through Git LFS, and the `.gitattributes` rules Cerbo writes SHALL say so. A vault whose `.gitattributes` lacks the rule SHALL get only the missing rule appended.

#### Scenario: Canvas committed as text
- **WHEN** a canvas is committed in a git-backed vault
- **THEN** the commit holds the JSON text of `canvas.json`, not an LFS pointer

### Requirement: Canvases merge by card in sync
When sync merges a `canvas.json` changed on both sides, it SHALL merge nodes and edges by id and field by field: a change on one side is taken, additions on either side are kept, a removal on one side of an item unchanged on the other is applied. The same field changed differently on both sides, a removed item changed on the other side, or an edge left pointing at a removed node SHALL stay a text conflict.

#### Scenario: Two cards moved on two devices
- **WHEN** one device moves card A and another moves card B, and sync merges
- **THEN** both moves are in the canvas and there is no conflict

#### Scenario: Same card moved on both devices
- **WHEN** both devices move card A to different places and sync merges
- **THEN** `canvas.json` is a text conflict, as any conflicting file

#### Scenario: Edge to a node removed elsewhere
- **WHEN** one device removes card A and the other adds an edge to A, and sync merges
- **THEN** `canvas.json` is a text conflict
