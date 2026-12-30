# temporary-objects Specification

## Purpose

Temporary objects let the agent show a detailed answer in the main area as a real Cerbo object (a note, a database or a canvas) without putting it into the vault. A temporary object lives outside the vault until the person saves it, and is gone when Cerbo closes.

## Requirements

### Requirement: Creating a temporary object

`page_create`, `database_create` and `canvas_create` SHALL take an optional `temporary` flag. With `temporary: true` the object SHALL be created outside the vault, and the result SHALL carry its UUID and `temporary: true`. Every other create tool SHALL refuse the flag. Creating a temporary object SHALL NOT wait for approval.

#### Scenario: A temporary note
- **WHEN** the agent calls `page_create` with the title "Q4 report" and `temporary: true`
- **THEN** the result SHALL carry a UUID and `temporary: true`, and the vault's folder SHALL hold no new file

#### Scenario: A temporary database
- **WHEN** the agent calls `database_create` with `temporary: true`
- **THEN** a temporary database SHALL exist and the vault SHALL hold no new file

#### Scenario: A memory cannot be temporary
- **WHEN** the agent calls `memory_create` with `temporary: true`
- **THEN** the call SHALL fail and nothing SHALL be created

#### Scenario: An ontology cannot be temporary
- **WHEN** the agent calls `ontology_create` with `temporary: true`
- **THEN** the call SHALL fail and nothing SHALL be created

#### Scenario: No approval in approve mode
- **WHEN** the session asks for approval of writes and the agent creates a temporary note
- **THEN** the note SHALL be created without an approval card

### Requirement: A window is needed

A temporary object SHALL be created only while a desktop or phone window is connected to the daemon for that vault. Without one, the call SHALL fail with a message that tells the agent to answer in text.

#### Scenario: Headless run
- **WHEN** an agent in `cerbo agent run` calls `page_create` with `temporary: true` and no window is open
- **THEN** the call SHALL fail, saying that no window can show a temporary object

### Requirement: Tools work on a temporary object by UUID

The read, update and edit tools of an object's type SHALL work on a temporary object by its UUID as on a vault object, and what they return SHALL carry `temporary: true`. Changing a temporary object SHALL NOT wait for approval.

#### Scenario: Extend a temporary note
- **WHEN** the agent calls `page_update` on a temporary note with its `base_version`
- **THEN** the note SHALL hold the new text and still be temporary

#### Scenario: Add a row to a temporary database
- **WHEN** the agent calls `database_edit` to add a row to a temporary database
- **THEN** the row SHALL be in the temporary database and the vault SHALL be unchanged

### Requirement: Not part of the vault

A temporary object SHALL NOT appear in the list tools, the search tools, SPARQL results, backlinks, the "All notes" tree, global search or link autocomplete, and SHALL NOT be indexed.

#### Scenario: Not listed
- **WHEN** a temporary note "Q4 report" exists and the agent calls `page_list`
- **THEN** "Q4 report" SHALL NOT be in the result

#### Scenario: Not found by search
- **WHEN** a temporary note holds the word "zebra" and the person searches the vault for "zebra"
- **THEN** the note SHALL NOT be among the results

### Requirement: Never committed or synced

A temporary object SHALL NOT be part of any commit or sync of the vault and SHALL NOT count as an uncommitted change.

#### Scenario: Sync with a temporary object
- **WHEN** a clean git-backed vault has one temporary note and the person syncs
- **THEN** no commit SHALL be made and the git status SHALL stay clean

### Requirement: Opens in the main area

When a temporary object is created, the window on that vault SHALL open it in the main area at once, in the editor or viewer of its type, after saving the edits of the object that was open. The person SHALL be able to edit it as any object of its type.

#### Scenario: A report appears
- **WHEN** the person has the page "Notes" open and the agent creates the temporary note "Q4 report"
- **THEN** the main area SHALL show "Q4 report" in the page editor, and going back SHALL show "Notes" with its edits kept

#### Scenario: A temporary database
- **WHEN** the agent creates a temporary database
- **THEN** the main area SHALL show it in the database viewer

#### Scenario: Edit a temporary note
- **WHEN** the person types into a temporary note, opens another page and comes back
- **THEN** the note SHALL hold what they typed

### Requirement: Marked as temporary

While a temporary object is open, the main area SHALL have a background that differs from an ordinary object's in both themes, and a bar above the object SHALL say that it is temporary and will be gone when Cerbo closes. The bar SHALL offer "Save to Vault" and "Discard". An ordinary object SHALL show neither the bar nor that background.

#### Scenario: The bar
- **WHEN** a temporary note is open
- **THEN** a bar above it SHALL read that the object is temporary and is deleted when Cerbo closes, with the buttons "Save to Vault" and "Discard"

#### Scenario: An ordinary page
- **WHEN** the person opens a vault page after a temporary one
- **THEN** the bar SHALL be gone and the background SHALL be the ordinary one

#### Scenario: The bar on a phone
- **WHEN** a temporary note is open on a phone-sized window
- **THEN** "Save to Vault" and "Discard" SHALL be on screen and the note SHALL scroll to its end

### Requirement: Temporary section in the sidebar

While the open vault has temporary objects, the sidebar SHALL show a "Temporary" section above the tree with one row per object: its title and type icon. Activating a row SHALL open the object. A row's menu SHALL offer Open, Save to Vault and Discard. With no temporary objects the section SHALL NOT be shown.

#### Scenario: Two temporary objects
- **WHEN** the agent created the temporary note "Q4 report" and the temporary database "Costs"
- **THEN** the "Temporary" section SHALL list both, and the tree below SHALL list neither

#### Scenario: Come back to a report
- **WHEN** the person opened another page and clicks "Q4 report" in the "Temporary" section
- **THEN** the main area SHALL show "Q4 report" with its bar

#### Scenario: No temporary objects
- **WHEN** the vault has no temporary object
- **THEN** the sidebar SHALL show no "Temporary" section

#### Scenario: The section on a phone
- **WHEN** the sidebar is shown on a phone-sized window with one temporary object
- **THEN** its row SHALL be on screen and open the object

### Requirement: Save to Vault

"Save to Vault" SHALL make the temporary object an ordinary object of the vault with the same UUID, title, virtual path and content, after saving its pending edits. From then on it SHALL be listed, indexed, searched, committed and synced as any object, the bar and the background SHALL go, and it SHALL leave the "Temporary" section.

#### Scenario: Save a report
- **WHEN** the person clicks "Save to Vault" on the temporary note "Q4 report"
- **THEN** the tree SHALL list "Q4 report", the bar SHALL be gone, the "Temporary" section SHALL not list it, and its UUID SHALL be unchanged

#### Scenario: Links stay valid
- **WHEN** the chat holds a link to a temporary note and the person saves the note
- **THEN** clicking the link SHALL open the saved note

#### Scenario: Saved object is committed
- **WHEN** the person saves a temporary note in a git-backed vault and syncs
- **THEN** the commit SHALL contain the note

#### Scenario: Save fails
- **WHEN** the object cannot be written into the vault
- **THEN** an error SHALL be shown and the object SHALL stay temporary with its content

### Requirement: Discard

"Discard" SHALL delete the temporary object at once, without the trash, after a confirmation. When it was open, the main area SHALL show the object that was open before it.

#### Scenario: Discard a report
- **WHEN** the person clicks "Discard" on the temporary note "Q4 report" and confirms
- **THEN** the note SHALL be gone from the "Temporary" section and the trash SHALL not hold it

#### Scenario: Discard cancelled
- **WHEN** the person clicks "Discard" and cancels
- **THEN** the note SHALL stay

### Requirement: Gone when Cerbo closes

Temporary objects that were not saved SHALL be deleted when the app quits. When the app starts, any temporary object left from before (a crash, a killed process, a phone) SHALL be deleted before anything is shown.

#### Scenario: Quit and start again
- **WHEN** the person quits with an unsaved temporary note and starts Cerbo again
- **THEN** the note SHALL NOT exist and the sidebar SHALL show no "Temporary" section

#### Scenario: After a crash
- **WHEN** the app was killed with a temporary note and is started again
- **THEN** the note SHALL NOT exist

### Requirement: A link to a temporary object that is gone

Opening a `cerbo:` link to a temporary object SHALL open it while it exists. When it no longer exists, Cerbo SHALL say that the temporary object is gone and SHALL keep the open object.

#### Scenario: Link after a restart
- **WHEN** the person clicks a chat link to a temporary note that was deleted at quit
- **THEN** a message SHALL say that the temporary object is gone, and the open object SHALL stay

### Requirement: The agent is told when to use one

The MCP server instructions, the `usage` and `management` guides and the skills made from them SHALL tell the agent: when an answer is a detailed report that does not fit a chat reply, choose the object type that fits it (a note for prose, a database for rows, a canvas for a diagram), create it with `temporary: true`, and reply in the chat with a short summary and a `cerbo:` link to it; create a vault object only when the person asked to keep it.

#### Scenario: Instructions name temporary objects
- **WHEN** an MCP client reads the server instructions
- **THEN** they SHALL say to create a detailed report as a temporary object of the fitting type and to link it in the reply

#### Scenario: A detailed report
- **WHEN** the person asks the agent to compare 137 pages in detail
- **THEN** the agent's instructions SHALL lead it to create a temporary object and to answer with a summary and its link

### Requirement: The agent knows the open object is temporary

When the open object named to the agent with a message is temporary, the note SHALL say so.

#### Scenario: Asking about the open report
- **WHEN** a temporary note is open and the person sends a message
- **THEN** the note about what is open SHALL name it as a temporary object
