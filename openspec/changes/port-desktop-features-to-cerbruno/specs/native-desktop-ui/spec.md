# Spec Delta

## MODIFIED Requirements

### Requirement: Object tree

The sidebar SHALL show the vault's objects in folders, in the order the vault stores. Clicking a folder SHALL open or close it. Clicking a page SHALL open it. Clicking another object SHALL show it in the main area with the viewer for its kind, and an attachment without a viewer SHALL open in the system's application.

#### Scenario: Stored order
- **WHEN** the vault stores an order for a folder's children
- **THEN** the tree SHALL list them in that order

#### Scenario: Database
- **WHEN** the person clicks a database
- **THEN** the main area SHALL show its title and the rows of its first table

#### Scenario: Attachment without a viewer
- **WHEN** the person clicks an attachment named `apples.zip`
- **THEN** it SHALL open in the system's application, and the main area SHALL keep what it shows

### Requirement: Live preview

In Write mode a page SHALL be edited in place, formatted as it is typed: headings, bold, italic, strikethrough, inline code, code blocks, quotes, lists, tasks, links, typed mentions, pictures and tables. Markdown syntax SHALL be hidden, except where the caret or selection is: an inline element SHALL show its marks while they touch that element, and a heading, list line, quote, code block or table while they are in it.

#### Scenario: Syntax hidden
- **WHEN** a page has the line `Some **bold** text` and the caret is on another line
- **THEN** the line SHALL read "Some bold text" with "bold" in bold

#### Scenario: Caret enters the line
- **WHEN** the caret moves to the start of that line, away from the bold word
- **THEN** the line SHALL still read "Some bold text"

#### Scenario: Caret touches the element
- **WHEN** the caret moves next to or into the bold word
- **THEN** the line SHALL read `Some **bold** text`

#### Scenario: Syntax inside code
- **WHEN** a code block contains `**not bold**`
- **THEN** it SHALL be shown as written

#### Scenario: Caret in a table
- **WHEN** the person clicks a drawn table
- **THEN** its Markdown source SHALL show for editing, and the drawn table SHALL return when the caret leaves it

## ADDED Requirements

### Requirement: Specs shared with the desktop app

Where a requirement here names another spec, `cerbruno` SHALL behave as that spec says for the desktop app in a Linux window. Parts of it about phones, other systems, the command line, MCP tools or the source layout of `cerbo-desktop` SHALL NOT bind `cerbruno`. Where this spec says something else, this spec SHALL win.

#### Scenario: A deliberate difference
- **WHEN** a named spec and this spec describe the same action differently
- **THEN** `cerbruno` SHALL do what this spec says

### Requirement: Window, navigation and dialogs

The window SHALL follow `desktop-window-chrome`, `desktop-window-toolbar`, `desktop-responsive-layout`, `navigation-history`, `desktop-uuid-page-navigation`, `application-lifecycle` and `modal-confirmation-dialogs`. Where older texts describe the toolbar differently, `desktop-window-toolbar` SHALL win. In a confirmation, Tab SHALL move between the buttons as the arrow keys do.

#### Scenario: Toolbar without the page path
- **WHEN** the page "Index" of the vault "Notes" is open in a wide window
- **THEN** the toolbar SHALL show the search button and no page path, and the window title SHALL be "Index — Notes"

#### Scenario: Tab in a confirmation
- **WHEN** the quit confirmation is open and the person presses Tab
- **THEN** the other button SHALL be marked, and Enter SHALL run it

### Requirement: Window border

A thin border around the window is allowed, although `desktop-window-chrome` asks for none. Moving, resizing and rounded corners SHALL work as that spec says.

#### Scenario: Resize without a system frame
- **WHEN** the person drags the bottom-right corner of a restored window
- **THEN** the window SHALL change its size in both directions

### Requirement: Shortcuts and commands

Shortcuts and commands SHALL follow `keyboard-shortcuts`, `global-hotkeys`, `command-palette`, `hotkeys-help` and `shortcuts-help`. Shortcuts that those specs give to the preview SHALL work in reading mode while no text field has the focus. No two commands that are available at the same time SHALL share a shortcut.

#### Scenario: Letter key while typing
- **WHEN** the person types `r` in Write mode
- **THEN** the letter SHALL be added to the page and no rename dialog SHALL open

#### Scenario: Letter key while reading
- **WHEN** a page is open in reading mode, no text field has the focus, and the person presses `r`
- **THEN** the rename dialog SHALL open

### Requirement: Look and themes

Colours, icons, control sizes and focus marks SHALL follow `design-tokens`, `icon-system`, `theme-management` and `theme-toggle-component`, in the light and the dark theme.

#### Scenario: Switch the theme
- **WHEN** the person presses `Ctrl+T` in the light theme
- **THEN** the whole window SHALL turn dark at once, and the dark theme SHALL be used at the next start

### Requirement: Sidebar and views

The sidebar SHALL follow `object-tree`, `desktop-page-tree`, `desktop-tree-editing`, `desktop-view-switcher`, `vault-views`, `sidebar-navigation`, `preview-scroll-hotkeys` and `vault-outside-changes`.

#### Scenario: Drag into a folder
- **WHEN** the person drops a page on a folder row
- **THEN** the page SHALL be in that folder, in the tree and in the vault's stored layout

### Requirement: Escape leaves the tree

Tab SHALL move through the rows of the tree, as `sidebar-navigation` says. Escape in the tree SHALL move the focus to the main area, once no menu of a row is open; in the floating tree of a narrow window it SHALL close the tree. A tree without rows SHALL NOT keep Tab.

#### Scenario: Escape after Tab
- **WHEN** the tree has the focus and the person presses Tab and then Escape
- **THEN** Tab SHALL stay in the rows, and after Escape the focus SHALL be in the main area

#### Scenario: Tree without rows
- **WHEN** the vault has no objects, the tree has the focus and the person presses Tab
- **THEN** the focus SHALL leave the tree

### Requirement: Creating, deleting and restoring objects

Objects SHALL be created, renamed, deleted and restored as `object-creation`, `page-crud`, `object-trash` and `trash-view` describe. A confirmation SHALL say what really happens: that a deleted object goes to the trash, and "permanently" only where nothing can be brought back.

#### Scenario: Delete a page
- **WHEN** the person deletes the page "Plans"
- **THEN** the question SHALL say that it moves to the trash and SHALL NOT say "permanently"

#### Scenario: Empty the trash
- **WHEN** the person empties the trash
- **THEN** the question SHALL say that the objects are deleted permanently

### Requirement: Typing ahead goes into the new page

What the person types after asking for a new note or page SHALL go into that page, however long making it takes, and SHALL NOT go into the page that was open before. If they go on in another text field, that field SHALL keep its text. If no page opens that could take the text, a message SHALL show it.

#### Scenario: Typing right after Ctrl+N
- **WHEN** the person is writing in the page "Old", presses `Ctrl+N` and types `plans` at once, on a slow disk
- **THEN** the new page SHALL have `plans`, and the file of "Old" SHALL NOT change

#### Scenario: The page cannot be made
- **WHEN** the person asks for a new page and types `abc`, and the page cannot be made
- **THEN** a message SHALL show `abc`, and the open page SHALL NOT have it

### Requirement: Missing headings are not added

`cerbruno` SHALL save a page without a first-level heading as it was typed, although `page-crud` asks for a heading made from the title.

#### Scenario: Save without a heading
- **WHEN** the person removes the heading of a page and the page is saved
- **THEN** the file SHALL have no heading

### Requirement: Temporary objects

Temporary objects SHALL follow `temporary-objects`. `cerbruno` SHALL clear them at start and at quit only while no other Cerbo app is running.

#### Scenario: Another app still shows one
- **WHEN** `cerbo-desktop` shows a temporary object and the person starts and quits `cerbruno`
- **THEN** the temporary object SHALL still be there in `cerbo-desktop`

### Requirement: Write mode

Write mode SHALL follow `live-preview-editing`, `editor-position-restore`, `editor-input-performance`, `page-open-performance` and `editor-attachment-drop`. Its link pickers SHALL follow `cerbo-link-autocomplete`, and SHALL list objects of every type with their type, title and path.

#### Scenario: Pick a page after a bracket
- **WHEN** the person types `[pla` and picks "Plans"
- **THEN** `[Plans](cerbo:///<uuid>)` with the uuid of that page SHALL replace the typed text

#### Scenario: Address picker opens at once
- **WHEN** the person types `[Text](cerbo://` with no closing bracket
- **THEN** the picker SHALL open, and a choice SHALL replace only the address

### Requirement: Reading and writing

Pages and canvases SHALL be shown for reading when the app starts. `Ctrl+E` and a round button SHALL switch between reading and writing, and `i` SHALL start writing in a page. The mode SHALL stay when another object opens. A page the person just created SHALL open for writing.

#### Scenario: First page after the start
- **WHEN** `cerbruno` starts and shows the page last open
- **THEN** the page SHALL be in reading mode, and typing SHALL NOT change it

#### Scenario: Switch and open another page
- **WHEN** the person presses `Ctrl+E` in reading mode and then opens another page
- **THEN** that page SHALL be in Write mode too

### Requirement: Reading mode

A page SHALL have a reading mode beside Write mode, as `markdown-rendering`, `page-task-list-interaction`, `semantic-annotations`, `visual-zoom`, `external-links` and `desktop-outline-panel` describe. Attachments of a page SHALL follow `page-attachments`. A diagram that cannot be drawn SHALL show its source.

#### Scenario: Tick a task while reading
- **WHEN** the person clicks the box of `- [ ] Buy 137 apples` in reading mode
- **THEN** the line in the file SHALL become `- [x] Buy 137 apples` and nothing else SHALL change

### Requirement: Raw HTML is shown as text

Raw HTML in a page or an agent message SHALL be shown as the text that was written. It SHALL NOT be rendered, run or left out.

#### Scenario: HTML in a page
- **WHEN** a page contains `<b>137</b>` and is open in reading mode
- **THEN** the page SHALL show the characters `<b>137</b>`

### Requirement: Following links

Links SHALL be resolved and followed as `cerbo-link-resolution` and `cerbo-uri-scheme` describe. A link to an object the vault does not have SHALL look broken in Write mode and in reading mode, and SHALL look whole again once the object is there.

#### Scenario: Link to a page
- **WHEN** the person clicks `[Plans](cerbo:///<uuid>)` in reading mode and the vault has that page
- **THEN** the page SHALL open

#### Scenario: Link to nothing
- **WHEN** a page links to a uuid that the vault does not have
- **THEN** the link SHALL look broken, and a click SHALL say so and keep the page open

### Requirement: Only cerbo links are internal links

`[Text](cerbo:///<uuid>)` SHALL be the only form of a link to an object of the vault. `[[Title]]` and `![[file]]` SHALL be shown as the text that was written, also where a spec named here gives them a meaning. They SHALL NOT open a picker, lead anywhere, show a picture or create a page. Of `slug-resolution`, only "Human-readable display" SHALL apply.

#### Scenario: Double brackets in a page
- **WHEN** a page contains `[[Plans]]` and `![[house.png]]` and the vault has both objects
- **THEN** reading mode and Write mode SHALL show exactly these characters, and a click on them SHALL open nothing

#### Scenario: Double brackets while typing
- **WHEN** the person types `[[pla` in Write mode
- **THEN** no picker SHALL open

### Requirement: Outside changes to the open page

Changes on disk SHALL be handled as `current-page-filesystem-sync` and `fs-change-diff-preview` describe, with a question only when the page has unsaved edits. Escape or a click outside SHALL close the question, change neither version, and leave a notice from which the person can still choose. In the comparison, Enter SHALL run the marked button.

#### Scenario: Escape changes nothing
- **WHEN** the question about an outside change is open and the person presses Escape
- **THEN** the file SHALL keep the other program's text, the person's text SHALL stay on screen, and the notice SHALL stay

#### Scenario: No unsaved edits
- **WHEN** another program changes the open page and the person has typed nothing
- **THEN** the page SHALL show the new text without a question

### Requirement: The question does not take typing

The question about an outside change SHALL NOT be answered by keys meant for the page. Until no key was pressed for one second, no key except Escape SHALL answer it; if the person was typing when it came, the keys SHALL go on into their text. The button marked first SHALL change neither version. Undo SHALL bring back the text that "Load changes" replaced.

#### Scenario: Typing goes on
- **WHEN** another program changes the open page while the person is typing, and they go on with `apples and pears` and Enter
- **THEN** their text SHALL have these words and the line break, and the question SHALL stay open without an answer

#### Scenario: Enter in the comparison
- **WHEN** the comparison is open, one second has passed, and the person presses Enter without choosing a button
- **THEN** the question SHALL close, and neither version SHALL change

#### Scenario: Undo a loaded version
- **WHEN** the person presses "Load changes" and then `Ctrl+Z` in Write mode
- **THEN** their own text SHALL be on screen again

### Requirement: The open object disappears

When another program, a sync or an agent removes the open object from the vault, `cerbruno` SHALL say so by its title. If its text has unsaved edits, the text SHALL stay on screen and the message SHALL say that.

#### Scenario: Removed while one types
- **WHEN** the open page "Plans" has unsaved text and another program removes the page
- **THEN** a message SHALL say that "Plans" is not in the vault any more and that the typed text is still there

### Requirement: Undo in steps

Undo in Write mode SHALL take back what was typed since the last pause of half a second or more, not everything typed since the caret was moved.

#### Scenario: Two pauses
- **WHEN** the person types `one`, waits, types ` two`, waits, types ` three` and presses `Ctrl+Z` once
- **THEN** the page SHALL have `one two`

### Requirement: A page that cannot be saved

While the open page cannot be saved, a bar above it SHALL say why and offer to try again or to discard the changes. Undo SHALL bring discarded text back. If the page was deleted elsewhere, Write mode SHALL say so and offer to restore the page with the person's text, to copy the text, or to discard it. When the person tries to leave in Write mode, the bar SHALL say that the page stays open until they choose. The buttons SHALL be on the screen however long the reason is.

#### Scenario: The folder cannot be written
- **WHEN** the person types in a page whose folder cannot be written, and opens another page
- **THEN** the page SHALL stay open with the reason and the text, and "Try again" SHALL save it once the folder can be written

#### Scenario: Deleted elsewhere
- **WHEN** another program deletes the page while the person types in it, and they choose "Restore with my text"
- **THEN** the page SHALL be in the vault again, with the person's text

#### Scenario: Give the text up
- **WHEN** a page cannot be saved and the person chooses "Discard changes"
- **THEN** the page SHALL show the last saved text, and another page SHALL open when asked for

### Requirement: Leaving waits for saves

Before it opens another object or vault, starts a git operation or quits, `cerbruno` SHALL save everything that is not saved. This includes what the person types while the next object or vault is still being read. When a save fails or takes longer than five seconds, it SHALL stay where it is and say why. When the person closes the window, it SHALL then ask whether to quit without saving.

#### Scenario: A save fails
- **WHEN** the open page cannot be written and the person opens another page
- **THEN** the first page SHALL stay open with its text, and the reason SHALL be shown

#### Scenario: Closing with a text that cannot be saved
- **WHEN** the open page cannot be written and the person closes the window
- **THEN** `cerbruno` SHALL ask "Quit without saving?", and Cancel SHALL keep the window and the text

#### Scenario: Quit with an unsaved canvas
- **WHEN** the person moves a card and quits at once
- **THEN** the canvas file SHALL have the new position

### Requirement: Messages leave the work alone

A message SHALL take the presses on it: they SHALL NOT reach what lies under it, and SHALL NOT close an open dialog. While a question is open, messages SHALL NOT cover its buttons. A warning or an error SHALL stay until it is closed, and the same message SHALL be shown once.

#### Scenario: Press on a message over a question
- **WHEN** a question is open and the person closes an error message with its button
- **THEN** the message SHALL be gone, and the question SHALL still be open

#### Scenario: Narrow window
- **WHEN** an error message and a question are shown in a window 360 points wide
- **THEN** both buttons of the question SHALL be free

### Requirement: Search, links and queries

Search SHALL follow `object-search` and `search-history`. The right panel SHALL follow `desktop-right-panel`, `backlinks`, `desktop-backlinks-panel` and `desktop-similar-notes-panel`, and the console `desktop-sparql-console`. While another process holds the index, `cerbruno` SHALL say that the answer is temporarily unavailable and try again.

#### Scenario: Index in use
- **WHEN** another process holds the index and the person opens the Links tab
- **THEN** the tab SHALL say that links are temporarily unavailable, and SHALL list them once the index is free

### Requirement: Links given at start

`cerbruno <link>` SHALL open the object the link names, as `os-link-handler` says for `cerbo-desktop`. It SHALL NOT register itself for `cerbo:` links, and a start with a link SHALL open its own window even when another one is running.

#### Scenario: Link to another vault
- **WHEN** the person runs `cerbruno cerbo://<vault>/<page>` with a registered vault
- **THEN** the window SHALL open that vault and show the page

#### Scenario: Links of other programs
- **WHEN** the person clicks a `cerbo:` link in another program
- **THEN** `cerbo-desktop` SHALL open it, as before

### Requirement: Managing vaults

Vaults SHALL be chosen, created, moved, renamed, removed and imported as `vault-selector`, `native-vault-selection`, `vault-management`, `vault-storage`, `vault-folder-name`, `vault-info`, `vault-layout-migration` and `vault-import-ui` describe. A folder SHALL be checked before it is registered. While another vault is being read, the window SHALL say so, and the open one SHALL stay usable.

#### Scenario: A folder that is no vault
- **WHEN** the person adds a folder `apples.cerbo` that holds no vault
- **THEN** the reason SHALL be shown and the folder SHALL NOT be in the vault list

#### Scenario: A vault that takes long to read
- **WHEN** a vault is open and the person chooses another one on a slow disk
- **THEN** the window SHALL show "Opening vault…" beside the open vault until the other one is there

### Requirement: A damaged vault does not look empty

A vault whose `cerbo.toml` cannot be read SHALL NOT be opened, and the window SHALL show the reason. When the order of the tree cannot be read, the sidebar SHALL say so with the reason and offer to read it again. Only a vault that was read and has no pages SHALL be called empty.

#### Scenario: Damaged cerbo.toml
- **WHEN** the last active vault has a `cerbo.toml` with a syntax error and the person starts `cerbruno`
- **THEN** the window SHALL say that it could not open the vault, with the name of that file, and SHALL NOT say that there are no pages

#### Scenario: Damaged order of the tree
- **WHEN** the file with the order of the tree is damaged, somebody repairs it, and the person presses "Try again"
- **THEN** the sidebar SHALL first show the reason, and then the rows

### Requirement: Databases and canvases

Databases SHALL be shown and edited as `database-editing` and `database-semantics` describe, and canvases as `canvas-editor` and `object-view-modes` describe. The choice of a viewer and the tabs beside it SHALL follow `object-viewers`.

#### Scenario: Edit a cell
- **WHEN** the person types 137 into a number cell and presses Enter
- **THEN** the table's file SHALL have 137 in that cell

#### Scenario: A value that does not fit
- **WHEN** the person types `many` into a number cell
- **THEN** the cell SHALL say what is wrong and the file SHALL keep the old value

### Requirement: No cell is cut off

When a table has a row with more cells than its header, `cerbruno` SHALL refuse every edit that would write that table, say which row it is, and leave the file as it is.

#### Scenario: Row that is too long
- **WHEN** the second row of a table has more cells than the header and the person edits a cell of the table
- **THEN** the cell SHALL say that row 2 has more cells than the header, and the file SHALL NOT change

### Requirement: A failed canvas save keeps the changes

When a canvas cannot be saved, the board SHALL stay as the person left it, with the reason and the choice to try again or to discard the changes. When the canvas was changed elsewhere meanwhile, the person's changes SHALL be made again on the newer canvas and saved, although `canvas-editor` asks to reload the canvas without them. If a text of somebody else is replaced that way, or a change has no place any more, `cerbruno` SHALL say so.

#### Scenario: The folder cannot be written
- **WHEN** the person moves a card and the canvas cannot be written
- **THEN** the card SHALL stay where it was dropped, the reason SHALL be shown, and "Try again" SHALL save the new place once the folder can be written

#### Scenario: Changed elsewhere
- **WHEN** the person moves one card and another program changes the text of another one before the canvas is saved
- **THEN** the file and the board SHALL have both changes

#### Scenario: Both changed one text
- **WHEN** the person and another program change the text of the same card
- **THEN** the file SHALL have the person's text, and a message SHALL quote the other one

### Requirement: Delete acts on what is selected

In a database, Delete and Backspace SHALL empty the selected cell. On a canvas in Write mode they SHALL remove the selected cards and edges. Only when nothing is selected there SHALL they ask whether to delete the whole object.

#### Scenario: Delete on a cell
- **WHEN** a cell is selected, not being edited, and the person presses Delete
- **THEN** the cell SHALL be empty in the table's file, and no question SHALL open

#### Scenario: Delete on a card
- **WHEN** a card is selected on a canvas in Write mode and the person presses Backspace
- **THEN** the card and its edges SHALL be gone from the canvas file, and the canvas SHALL stay

### Requirement: PDF files open outside

A PDF attachment SHALL open in the system's application, not in the window.

#### Scenario: Open a PDF
- **WHEN** the person clicks the attachment `report.pdf`
- **THEN** the system's PDF application SHALL open it

### Requirement: Ontologies without a drawn schema

Ontologies SHALL be shown and changed as `ontology-viewer` and `ontology-management` describe, with the tree, the search and the card of a class or property. There SHALL be no Schema view and no button for it.

#### Scenario: Open an ontology
- **WHEN** the person opens an ontology
- **THEN** its class tree SHALL show, and selecting a class SHALL show its parents and properties in the card

### Requirement: Agent sessions

The Agent tab SHALL follow `desktop-agent-panel`, `agent-sessions`, `agent-session-history`, `agent-tool-calls`, `agent-model-choice`, `agent-context-pill`, `agent-memory` and `agilo-agent`.

#### Scenario: Approve a change
- **WHEN** an agent asks to change a page and the person approves it
- **THEN** the page SHALL change, and an open copy of it SHALL show the new text

### Requirement: Agent settings

Settings of the agents SHALL follow `agent-vault-permissions`, `agent-host-access`, `agent-host-paths-panel`, `agent-mcp-switches`, `agilo-setup` and `agilo-openrouter`.

#### Scenario: A stored key stays hidden
- **WHEN** a provider key is stored and the person opens the settings
- **THEN** the key SHALL be shown masked

### Requirement: An API key stays with its server

A stored API key of Agilo SHALL be used only for the address it was stored for; all addresses of OpenRouter count as one. Saving another address without a key SHALL store nothing and say for which server the stored key is.

#### Scenario: Another server without a key
- **WHEN** a key for OpenRouter is stored, and the person enters another address and saves with an empty key field
- **THEN** nothing SHALL be stored, the new server SHALL NOT get the key, and the reason SHALL be shown

### Requirement: Git

Commit, sync, cloning, history and sign-in SHALL follow `vault-git`, `vault-git-credentials`, `vault-git-lfs`, `vault-history-view` and `desktop-history-panel`. No page SHALL be written while a git operation started in `cerbruno` runs; edits made meanwhile SHALL be saved after it.

#### Scenario: Typing during a sync
- **WHEN** the person types in the open page while a sync runs
- **THEN** the typed text SHALL be saved after the sync, and nothing the sync brought SHALL be lost

### Requirement: One daemon for all clients

`cerbruno` SHALL use the daemon that the other clients use, as `desktop-daemon-client` and `daemon-version-handover` describe, and SHALL leave it running when it closes. Without a daemon, pages, the tree, search, databases and canvases SHALL keep working, and the agent and git SHALL say that they are unavailable and why.

#### Scenario: Daemon cannot start
- **WHEN** the daemon cannot be started
- **THEN** the person SHALL still be able to edit and save a page, and the Agent tab SHALL show the reason and a way to try again
