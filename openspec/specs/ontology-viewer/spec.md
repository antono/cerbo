# ontology-viewer Specification

## Purpose
How an Ontology object is shown: a viewer with two views of its vocabulary, a Tree of classes for finding a type and a Schema graph for seeing how types relate, sharing one card with the selected type's details and the pages that use it, and a dialog to add types to a vocabulary the vault owns. On desktop and phone.

## Requirements

### Requirement: Ontologies open in the ontology viewer

Opening an Ontology object (from the tree, search, a link or the agent) SHALL show it in the ontology viewer in the editor area, never as a Markdown page. The viewer SHALL show the object's title, its prefix and namespace when the vault's map has them, its source address for an imported ontology, and its description when the vocabulary has one. The right panel of an ontology SHALL offer Links, Agent and History.

#### Scenario: Open an imported ontology
- **WHEN** the user opens the Schema.org ontology object of a vault
- **THEN** the ontology viewer SHALL show "Schema.org", the prefix `schema` and namespace `https://schema.org/`
- **THEN** no page editor SHALL be shown

#### Scenario: An ontology that could not be read
- **WHEN** an ontology object has no readable vocabulary
- **THEN** the viewer SHALL say that the ontology has no readable vocabulary and why

### Requirement: Two views, Tree and Schema

The viewer SHALL offer two views of the vocabulary, Tree and Schema, with Tree shown first. Both SHALL share one selected class or property: switching views SHALL keep the selection.

#### Scenario: Switch views keeps the selection
- **WHEN** the user selects class `Recipe` in the Tree view and switches to Schema
- **THEN** the Schema view SHALL show `Recipe` selected and its card

### Requirement: Tree view

The Tree view SHALL show the vocabulary's classes as an indented hierarchy by subclass relation: a class whose parents are not declared in the vocabulary SHALL be a root, grouped under its external parent's name when it has one; a class with several parents SHALL appear under each. Children SHALL be sorted by name and can be expanded and collapsed. Each class SHALL show how many pages of the vault are annotated with it, when any are. The view SHALL also list the vocabulary's properties.

#### Scenario: Hierarchy
- **WHEN** a vocabulary declares `Dish`, and `Soup` with parent `Dish`
- **THEN** the tree SHALL show `Dish` as a root with `Soup` under it

#### Scenario: External parent
- **WHEN** a vault vocabulary declares `Idea` with parent `schema:CreativeWork`
- **THEN** `Idea` SHALL appear under a group named `schema:CreativeWork`

### Requirement: Searching the tree

A search field SHALL filter the Tree view's classes and properties by name and label, keeping the ancestors of a match visible.

#### Scenario: Search
- **WHEN** the user types `sou` in the search field
- **THEN** the tree SHALL show `Soup` and its ancestor `Dish`, and hide classes that neither match nor lead to a match

### Requirement: Card of a class or property

Selecting a class or a property SHALL show its card: label, compact name, full IRI with a copy action, description, parents and subclasses (selecting one moves the selection), and for a class the properties whose domain is the class with their ranges, and the vault's pages annotated with the class (opening one opens the page). For a property the card SHALL show its domain and range.

#### Scenario: Pages using a class
- **WHEN** page "Pie" annotates `[Pie]{my:Recipe}` and the user selects `Recipe`
- **THEN** the card SHALL list "Pie", and choosing it SHALL open that page

### Requirement: Schema view

The Schema view SHALL draw classes as nodes and subclass relations as edges from class to parent, and each property with a class domain and a class range as a labelled edge from domain to range. Classes not declared in the vocabulary SHALL be drawn dimmed. The drawing SHALL pan and zoom, by mouse and by touch. Selecting a node SHALL select its class and show its card.

#### Scenario: Subclass edge
- **WHEN** `Soup` has parent `Dish`
- **THEN** the schema SHALL show an edge from `Soup` to `Dish`

#### Scenario: Property edge
- **WHEN** property `ingredient` has domain `Recipe` and range `Food`
- **THEN** the schema SHALL show an edge labelled `ingredient` from `Recipe` to `Food`

### Requirement: Schema of a large vocabulary

When the vocabulary has more than 150 classes the Schema view SHALL start with the selected class's neighbourhood (classes within two steps) and SHALL offer to show all classes; otherwise it SHALL show all classes.

#### Scenario: Schema.org starts with a neighbourhood
- **WHEN** the user opens the Schema view of Schema.org with `Recipe` selected
- **THEN** the schema SHALL show `Recipe` and the classes within two steps of it, not all classes

### Requirement: Adding a type to a vault-owned vocabulary

For a vocabulary owned by the vault the viewer SHALL offer Add type: a name, an optional label, description and parent chosen from the vocabulary's classes. The new class SHALL be stored in the vocabulary and selected. Imported and bundled vocabularies SHALL NOT offer Add type.

#### Scenario: Add a subclass
- **WHEN** the user adds `Soup` with parent `Dish` to a vault-owned vocabulary
- **THEN** the tree SHALL show `Soup` under `Dish`, selected

#### Scenario: Imported vocabulary cannot be changed
- **WHEN** the user opens the Schema.org ontology
- **THEN** no Add type action SHALL be shown

### Requirement: Ontology viewer on a phone

On a phone-sized window the Tree view SHALL fill the screen and selecting an item SHALL show its card full-screen with a way back to the tree; the Schema view SHALL fill the screen and show a selected class's card in a sheet. The view switch, Add type and every card action SHALL be reachable on the screen.

#### Scenario: Card on a phone
- **WHEN** the user taps `Soup` in the tree on a phone
- **THEN** the card of `Soup` SHALL fill the screen
- **THEN** going back SHALL show the tree again
