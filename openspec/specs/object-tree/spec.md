# object-tree Specification

## Purpose
Shows every object of the vault, not only pages, in the "All notes" sidebar tree, placed by its virtual path, so objects of any type can be found, opened, moved, renamed and deleted there.

## Requirements

### Requirement: Tree lists every object but views
The "All notes" tree SHALL list every object of the vault except views (the default view included), placed by its virtual path; an object without one SHALL be at the root. The layout's pinned folders and order SHALL apply to these rows as to pages.

#### Scenario: Ontology at the root
- **WHEN** the vault holds an ontology with no virtual path
- **THEN** the tree shows it at the root

#### Scenario: Views are not rows
- **WHEN** the vault holds the default view and the view "Reading"
- **THEN** neither is a row of the tree

### Requirement: Object rows
A row SHALL show the object's title and its type's icon, and SHALL name the type to assistive technology. Activating it SHALL open the object as opening its `cerbo:` link does: a page in the editor, any other object in its viewer.

#### Scenario: Open an image
- **WHEN** the person clicks the row of the attachment `map.png`
- **THEN** the image viewer shows `map.png`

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

### Requirement: Type filter
The tree SHALL have a filter of object types offering each type present in the vault. The filter SHALL be kept per vault on this device and SHALL NOT be written into the vault. By default every type SHALL be shown except attachments and agent memories.

#### Scenario: Attachments and agent memories hidden by default
- **WHEN** a vault is opened for the first time on this device
- **THEN** the tree shows pages, ontologies databases and canvases, and no attachments or agent memories

#### Scenario: Show attachments
- **WHEN** the person turns attachments on in the filter and reopens the vault
- **THEN** attachments are shown

### Requirement: Folders under the filter
A folder SHALL be shown when it is pinned or holds at least one shown row. Delete folder SHALL be offered only for a folder that holds no object of any type, shown or hidden.

#### Scenario: Folder of hidden attachments
- **WHEN** the folder `img` holds only attachments and attachments are hidden
- **THEN** `img` is not shown

#### Scenario: Hidden content blocks delete
- **WHEN** the pinned folder `img` holds a hidden attachment
- **THEN** its row menu does not offer Delete folder

### Requirement: Folder rename moves every object
Renaming or moving a folder SHALL change the virtual path of every object under it, of any type and whether shown or hidden by the filter, as it does for pages.

#### Scenario: Rename a folder holding an attachment
- **WHEN** the folder `img` holds a page and a hidden attachment and the person renames it to `images`
- **THEN** both the page and the attachment have the virtual path `images`

### Requirement: Object tree on a phone
On a phone-sized window the filter, every row of a tree that mixes types and every row menu entry SHALL be reachable on screen.

#### Scenario: Phone filter
- **WHEN** the window is phone-sized and the person opens the type filter
- **THEN** every type in it is on screen and can be toggled
