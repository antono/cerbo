## ADDED Requirements

### Requirement: A type is a folder
An object type SHALL be definable by a folder with `type.toml`, an HTML page and its scripts, either shipped with Cerbo or in `types/<id>/` of a vault. A manifest that does not parse, or whose id or class is taken, SHALL be reported with its file name and SHALL NOT affect other types.

#### Scenario: A type in the vault
- **WHEN** a vault holds a valid `types/kanban/` and the person has allowed it
- **THEN** the New menu offers "Kanban board" and a new one appears in the tree

#### Scenario: Broken manifest
- **WHEN** `types/kanban/type.toml` is not valid
- **THEN** the application names the file and the error, and every other object still opens

### Requirement: The page shows and edits the object
Opening an object of such a type SHALL show its page in the main area, with the application's own header, mode switch, history and right panel. For `cerbo-gtk` this takes precedence over the requirement that it loads no web engine. No web process SHALL start before the first such object is opened.

#### Scenario: Edit and save
- **WHEN** the page saves changed data with the version it read
- **THEN** the object's data file holds it, and the change is in the vault's history like any other

#### Scenario: Changed elsewhere
- **WHEN** the data file changed since the page read it and the page saves
- **THEN** the save is refused, the file is unchanged and the page is told to read again

#### Scenario: Only native objects
- **WHEN** the person opens only notes and databases
- **THEN** no WebKit process runs

### Requirement: The page is closed in
A page SHALL reach only its type's files, its object's data and the script interface. It SHALL have no network, no file access and no way to leave its address.

#### Scenario: Network
- **WHEN** a page requests an address on the network
- **THEN** the request fails and nothing is sent

### Requirement: A vault's code needs permission
Code from a vault SHALL run only after the person allowed that type on this device. When its files change, the application SHALL ask again.

#### Scenario: A vault from somebody else
- **WHEN** the person opens an object of a type they have not allowed
- **THEN** the application names the type and asks, and no script of it has run

### Requirement: One canvas editor
`cerbo-gtk` SHALL show canvases with the same editor source as the web desktop, as specified in `canvas-editor` and `canvas-object`.

#### Scenario: The same board
- **WHEN** a canvas with text cards, groups, colours and labelled edges is opened in both applications
- **THEN** both show the same cards, groups, colours, edges and labels

#### Scenario: A panel opens beside the board
- **WHEN** a canvas is opened and a side panel then makes the board narrower, before the person moved the view
- **THEN** the whole board is still in view
