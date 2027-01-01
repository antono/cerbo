## MODIFIED Requirements

### Requirement: The object types

Cerbo SHALL have seven built-in object types: Note, Memory, Database, Canvas, Ontology, View and Attachment. A vault MAY add types of its own (`web-object-types`). Each object SHALL be stored in `vault/<uuid>/` with its class in `meta.ttl`. Core SHALL hold the table of types (each type's label, its text files and whether it is diffable), and the daemon and the desktop app SHALL take it from core.

#### Scenario: Each type has its class and files
- **WHEN** an object of each built-in type is stored
- **THEN** a Note SHALL have `schema:NoteDigitalDocument` and `page.md`, a Memory `cerbo:AgentMemory` and `page.md`, a Database `schema:Dataset`, `schema.toml` and `tables/<name>.csv`, a Canvas `cerbo:Canvas` and `canvas.json`, an Ontology `schema:DefinedTermSet` and `ontology.ttl`, a View `schema:ItemList` and `view.toml`, and an Attachment `schema:MediaObject` and the attached file

#### Scenario: The desktop app reads the table
- **WHEN** the desktop app asks for the object types of a vault without types of its own
- **THEN** it SHALL get Note, Memory, Database, Canvas, Ontology, View and Attachment with their labels and diffable flags, as core defines them

#### Scenario: A vault's own type
- **WHEN** a vault defines the type `kanban` with the data file `board.json`
- **THEN** the table also holds it, diffable, with `board.json` as its text file
