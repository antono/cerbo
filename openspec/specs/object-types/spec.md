# object-types Specification

## Purpose
The one table of Cerbo's object types (Note, Memory, Database, Canvas, Ontology, View, Attachment): how each is stored, its text files and whether it can be shown as a diff. Core holds it; the daemon and the desktop app read it from core.

## Requirements

### Requirement: The object types

Cerbo SHALL know exactly seven object types: Note, Memory, Database, Canvas, Ontology, View and Attachment. Each SHALL be stored in `vault/<uuid>/` with its class in `meta.ttl`. Core SHALL hold the table of types (each type's label, its text files and whether it is diffable), and the daemon and the desktop app SHALL take it from core.

#### Scenario: Each type has its class and files
- **WHEN** an object of each type is stored
- **THEN** a Note SHALL have `schema:NoteDigitalDocument` and `page.md`, a Memory `cerbo:AgentMemory` and `page.md`, a Database `schema:Dataset`, `schema.toml` and `tables/<name>.csv`, a Canvas `cerbo:Canvas` and `canvas.json`, an Ontology `schema:DefinedTermSet` and `ontology.ttl`, a View `schema:ItemList` and `view.toml`, and an Attachment `schema:MediaObject` and the attached file

#### Scenario: The desktop app reads the table
- **WHEN** the desktop app asks for the object types
- **THEN** it SHALL get Note, Memory, Database, Canvas, Ontology, View and Attachment with their labels and diffable flags, as core defines them

### Requirement: Diffable types

A type SHALL be diffable when its files are text: Note, Memory, Database, Canvas, Ontology and View are diffable, Attachment is not. The text files of a diffable type SHALL be, in this order: `page.md` (Note, Memory); `schema.toml`, then `tables/*.csv` by name (Database); `canvas.json` (Canvas); `ontology.ttl` (Ontology); `view.toml` (View).

#### Scenario: A database diffs its schema and tables
- **WHEN** the text files of a database with the tables "Tasks" and "Bugs" are listed
- **THEN** they SHALL be `schema.toml`, `tables/Bugs.csv`, `tables/Tasks.csv`

#### Scenario: A canvas diffs its board
- **WHEN** the text files of a canvas are listed
- **THEN** they SHALL be `canvas.json`

#### Scenario: An attachment is not diffable
- **WHEN** the type table is asked whether Attachment is diffable
- **THEN** it SHALL answer no

### Requirement: A legacy web page reads as a Note

There SHALL be no `Source` type. An object whose `meta.ttl` records `schema:WebPage`, and the JSON type name `"Source"`, SHALL read as a Note; the vault SHALL NOT be rewritten for it.

#### Scenario: An old imported page
- **WHEN** a vault holds an object whose `meta.ttl` says `rdf:type schema:WebPage`
- **THEN** it SHALL be listed and opened as a Note, and its `meta.ttl` SHALL stay unchanged until the object is next saved
