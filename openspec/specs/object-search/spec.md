# object-search Specification

## Purpose
The search box (`Ctrl+P`) finds every object of the open vault by its title, not pages only, and opens each the way a `cerbo:` link to it opens.

## Requirements

### Requirement: Search finds every object type
The search box SHALL list every object of the open vault whose title contains the typed text, case-insensitively and reading `ё` as `е`: pages, databases, attachments, views and any other type that can be opened. With text typed, hits SHALL be ordered by how well the title matches (the whole title, then its start, then the start of a word, then anywhere), then by the search history, then pages before other objects, then by title. With nothing typed, the objects of the search history SHALL come first, then pages in the order the vault lists them, then the other objects by title. A page SHALL be listed once. The default view ("All notes") and objects that cannot be opened SHALL be left out. At most 15 objects SHALL be listed. Each hit that is not a page SHALL show its type ("Database", "Image", "View", …) and its kind's icon.

#### Scenario: Database by title
- **WHEN** the user opens search in a vault with the database "Library" and types "libr"
- **THEN** "Library" is listed with the type "Database"

#### Scenario: Pages first without history
- **WHEN** search opens with nothing typed and the search history is empty
- **THEN** the pages come first, then the other objects by title

#### Scenario: Better match first
- **WHEN** the vault has the page "My library notes" and the database "Library" and the user types "library"
- **THEN** "Library" is listed before "My library notes"

### Requirement: Opening a hit
Enter or a click on a hit SHALL close search and open the object as a `cerbo:` link to it opens: a page in the editor, a database in its viewer, an attachment in its viewer or the system's application, a view in the sidebar. This SHALL work on a phone-sized window as well.

#### Scenario: Open a database from search
- **WHEN** the user selects "Library" in search and presses Enter
- **THEN** search closes and the database viewer shows "Library"

### Requirement: Search shows the icon of every object type

Each search hit that is not a page SHALL show its type and its own icon. For a type with no creation kind, such as a Memory, the icon SHALL be the same as its sidebar tree row's icon (Brain for a Memory). Activating a Memory hit SHALL open the memory in the page editor.

#### Scenario: Agent memory by title
- **WHEN** the user opens search in a vault with the memory "Trip rule" and types "trip"
- **THEN** "Trip rule" is listed with the type "Agent memory" and its Brain icon, and pressing Enter opens the memory in the page editor
