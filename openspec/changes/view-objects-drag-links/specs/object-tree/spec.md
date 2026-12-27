# Spec Delta

## MODIFIED Requirements

### Requirement: Object row actions

Every object's row menu SHALL offer Open, Add to chat context, Copy link,
Move to…, Rename, Move up, Move down, Add to view entries for every other
view, and Delete. Copy link SHALL copy a `cerbo:` Markdown link to the object.
Move SHALL change only the object's virtual path; Rename SHALL change only its
title; Delete SHALL move it to the trash after confirmation; Add to chat
context SHALL add the object to the agent composer's context. Add to view
SHALL be offered for notes, canvases, databases, attachments and every other
object, not only notes.

#### Scenario: Move an ontology
- **WHEN** the person moves the ontology "Vocab" to the folder `meta`
- **THEN** its virtual path is `meta`, its other files are unchanged, and the tree shows it under `meta`

#### Scenario: Rename an attachment
- **WHEN** the person renames the attachment titled `map.png` to `Berlin map`
- **THEN** its title is `Berlin map` and its file keeps its name

#### Scenario: Add an ontology to the chat context
- **WHEN** the person chooses Add to chat context on the ontology "Vocab"
- **THEN** the agent composer shows a chip "Vocab"

#### Scenario: Add a canvas to a view
- **WHEN** the person chooses "Add to view: Reading" on the canvas "Board"
- **THEN** the canvas appears at the root of the Reading view

#### Scenario: Copy an object link
- **WHEN** the person chooses Copy link on the attachment "map.png"
- **THEN** the clipboard holds a Markdown link to its `cerbo:` object URI
