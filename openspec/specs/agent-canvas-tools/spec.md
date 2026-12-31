# agent-canvas-tools Specification

## Purpose

Lets an agent working in a vault through the `cerbo` MCP server list, read,
create and change the vault's canvases, under the same permission and
approval rules as every other agent change.

## Requirements

### Requirement: Listing canvases
The `cerbo` MCP server SHALL offer `canvas_list`, which returns every Canvas object of the vault as its uuid, title, virtual path and number of nodes and edges. It SHALL be offered at every agent permission level.

#### Scenario: A vault with one canvas
- **GIVEN** a vault with the note "Trip" and a canvas "Map" with two cards
- **WHEN** the agent calls `canvas_list`
- **THEN** it gets one entry: the uuid of "Map", its title, its virtual path and two nodes

### Requirement: Reading a canvas
The server SHALL offer `canvas_read`, which takes a canvas uuid and returns its title, its nodes and edges as JSON Canvas, and, for each `file` card, the title of the object it names. It SHALL refuse a uuid that is not a canvas and say what the object is.

#### Scenario: Cards with titles
- **GIVEN** a canvas with a card for the note "Ann"
- **WHEN** the agent calls `canvas_read` with the canvas's uuid
- **THEN** the card comes back with `file: cerbo:///<uuid of Ann>` and the title "Ann"

#### Scenario: Not a canvas
- **WHEN** the agent calls `canvas_read` with the uuid of a note
- **THEN** the call fails and the error says the object is a note, not a canvas

### Requirement: Creating a canvas
The server SHALL offer `canvas_create`, which takes a title and an optional folder and creates an empty canvas, as the desktop's New canvas does. It SHALL return the new uuid.

#### Scenario: A new canvas in a folder
- **WHEN** the agent calls `canvas_create` with the title "Map" and the folder `projects`
- **THEN** an empty canvas "Map" with the virtual path `projects` exists, and its uuid is returned

### Requirement: Editing a canvas
The server SHALL offer `canvas_edit`, which takes a canvas uuid and a list of operations applied together or not at all: add, update (the given fields only) or remove a node; add, update or remove an edge. Removing a node SHALL remove its edges. A node or edge added without an id SHALL get one. It SHALL return the ids of added items and the canvas's node and edge count.

#### Scenario: A small map in one call
- **WHEN** the agent calls `canvas_edit` adding cards for "Ann" and "Book" and an edge labelled `schema:author` between them
- **THEN** the canvas has both cards and the edge, and the call returns their three ids

#### Scenario: One bad operation
- **WHEN** one of three operations names a node that is not on the canvas
- **THEN** the call fails, names that operation, and the canvas is unchanged

### Requirement: Canvas writes are judged like other writes
`canvas_create` and `canvas_edit` SHALL be writes: hidden at the `read` permission, waiting for a person at `approve`, applied at `auto`, entered in the agent change log and credited in the next commit. The approval summary SHALL name the canvas and count the nodes and edges added, changed and removed. `page_delete` SHALL move a canvas to the vault trash like any object.

#### Scenario: Approval summary
- **WHEN** at `approve` the agent calls `canvas_edit` on "Map" adding two cards and an edge
- **THEN** the person is asked to approve a change to "Map" that adds 2 nodes and 1 edge

### Requirement: Canvas tools in the guides
The `usage` and `management` guides and their skill files SHALL describe the canvas tools, the card kinds, and that a CURIE edge label between object cards becomes a triple.

#### Scenario: Guide names the tools
- **WHEN** the agent reads the management guide
- **THEN** it finds `canvas_create` and `canvas_edit` with their operations
