# object-search Specification

## Purpose
The search box (`Ctrl+P`) finds every object of the open vault by its title, not pages only, and opens each the way a `cerbo:` link to it opens.

## Requirements

### Requirement: Search finds every object type
The search box SHALL list every openable object of the open vault whose title contains the typed text, ignoring case and `ё`/`е`: pages, databases, attachments, views and any other type. The default view ("All notes") SHALL be left out, and each object SHALL be listed once. At most 15 objects SHALL be listed. Each hit that is not a page SHALL show its type ("Database", "Image", "View", …) and its kind's icon.

#### Scenario: Database by title
- **WHEN** the user opens search in a vault with the database "Library" and types "libr"
- **THEN** "Library" is listed with the type "Database"

#### Scenario: Pages first
- **WHEN** search opens with nothing typed and this device has no search history for the vault
- **THEN** the pages come first, then the other objects by title

#### Scenario: ё and е are one letter
- **WHEN** the vault has the page "Ёлка" and the user types "елк"
- **THEN** "Ёлка" is listed

### Requirement: Opening a hit
Enter or a click on a hit, in Objects or Text mode, SHALL close search, record the object in the search history and open it the way a `cerbo:` link to it opens: a page in the editor, a database in its viewer, an attachment in its viewer or the system's application, a view in the sidebar. This SHALL work on a phone-sized window as well.

#### Scenario: Open a database from search
- **WHEN** the user selects "Library" in search and presses Enter
- **THEN** search closes, the database viewer shows "Library" and "Library" is in the search history

#### Scenario: Open a text hit on a phone
- **WHEN** on a phone-sized window the user taps a hit in Text mode
- **THEN** search closes and the page opens in the editor

### Requirement: Search shows the icon of every object type

Each search hit that is not a page SHALL show its type and its own icon. For a type with no creation kind, such as a Memory, the icon SHALL be the same as its sidebar tree row's icon (Brain for a Memory). Activating a Memory hit SHALL open the memory in the page editor.

#### Scenario: Agent memory by title
- **WHEN** the user opens search in a vault with the memory "Trip rule" and types "trip"
- **THEN** "Trip rule" is listed with the type "Agent memory" and its Brain icon, and pressing Enter opens the memory in the page editor

### Requirement: Order of title hits
With text typed, hits SHALL be ordered by match: the whole title first, then titles that start with the text, then titles with a word that starts with it, then the rest. Within each group, objects with a higher search-history rank (spec `search-history`) SHALL come first, then pages before other objects, then by title.

#### Scenario: Start of title beats middle
- **WHEN** the vault has "Notebook" and "My notes" and the user types "note"
- **THEN** "Notebook" is listed before "My notes"

#### Scenario: History breaks a tie
- **WHEN** "Berlin trip" and "Berlin flat" both start with "berl" and "Berlin flat" was opened from search yesterday
- **THEN** "Berlin flat" is listed first

### Requirement: Empty search box lists the search history first
With nothing typed, the box SHALL list the objects from this device's search history first, by rank (spec `search-history`). It SHALL then list the remaining pages in the order the vault lists them, then the other objects by title. History entries for objects that are gone or cannot be opened SHALL be skipped.

#### Scenario: Recently searched page on top
- **WHEN** the user opened "Groceries" from search twice today and then opens search again
- **THEN** "Groceries" is the first hit and is selected

#### Scenario: No history
- **WHEN** search opens with nothing typed on a device with no search history for the vault
- **THEN** the pages come first in vault order, then the other objects by title

### Requirement: Text mode searches the pages' text
The search box SHALL have a Text mode beside Objects and Commands, reached by its button or by starting the query with `?`. Switching modes SHALL keep the typed text. Text mode SHALL run the hybrid search (spec `hybrid-search`) over the text after `?` and list at most 20 pages. Each hit SHALL show its title, the heading of the section that matched (if any) and, for a page found by words, a snippet.

#### Scenario: Find a page by its text
- **WHEN** a page titled "Week 12" says "the boiler was serviced" and the user types "?boiler service"
- **THEN** "Week 12" is listed with a snippet containing "boiler"

#### Scenario: Switch keeps the text
- **WHEN** the user typed "boiler" in Objects mode and presses the Text button
- **THEN** the query reads "?boiler" and text hits are listed

### Requirement: Text mode keeps up with typing
Text mode SHALL search after the person pauses typing for about 150 ms. Only one search SHALL run at a time, and an answer for an older query SHALL never replace the list for a newer one. While a search runs, the previous hits SHALL stay on screen with a quiet busy mark. If the vault has no embeddings, Text mode SHALL use the word index alone, say so in one line, and never start a model download.

#### Scenario: Fast typing
- **WHEN** the user types "?boiler" one letter at a time
- **THEN** the list ends up showing the hits for "boiler" and never shows hits for a shorter query after them

#### Scenario: No embeddings yet
- **WHEN** the vault has no embeddings and the user types "?boiler"
- **THEN** word hits are listed with a note that search by meaning is not ready
