# object-search Specification

## Purpose
The search box (`Ctrl+P`) finds every object of the open vault by its title, not pages only, and opens each the way a `cerbo:` link to it opens.

## Requirements

### Requirement: Search finds every object type
The search box SHALL list every object of the open vault whose title contains the typed text, case-insensitively: pages, databases, attachments, views and any other type that can be opened. Pages SHALL come first, in the order the vault lists them, then the other objects by title. A page SHALL be listed once. The default view ("All notes") and objects that cannot be opened SHALL be left out. At most 15 objects SHALL be listed. Each hit that is not a page SHALL show its type ("Database", "Image", "View", …) and its kind's icon.

#### Scenario: Database by title
- **WHEN** the user opens search in a vault with the database "Library" and types "libr"
- **THEN** "Library" is listed with the type "Database"

#### Scenario: Pages first
- **WHEN** search opens with nothing typed
- **THEN** the pages come first, then the other objects by title

### Requirement: Opening a hit
Enter or a click on a hit SHALL close search and open the object as a `cerbo:` link to it opens: a page in the editor, a database in its viewer, an attachment in its viewer or the system's application, a view in the sidebar. This SHALL work on a phone-sized window as well.

#### Scenario: Open a database from search
- **WHEN** the user selects "Library" in search and presses Enter
- **THEN** search closes and the database viewer shows "Library"
