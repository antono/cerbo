# desktop-agent-panel Specification

## Purpose
The Agent tab lets the user talk to an agent about the open vault and decide what it may change.

## Requirements

### Requirement: Chat feed

The Agent tab SHALL show the session as a feed: the user's messages, the agent's replies as they stream in, and one compact row per tool call with its name, short arguments and result state (running, done, failed). A long feed SHALL stay scrolled to the newest message unless the user scrolled up.

#### Scenario: Streaming reply
- **WHEN** the agent is answering
- **THEN** its reply text SHALL appear as it arrives

#### Scenario: Tool call row
- **WHEN** the agent searches pages
- **THEN** a row SHALL show the tool, its query and, when done, the result count

### Requirement: Header controls

The tab header SHALL show the name of the chosen agent, the connection state, a New session action, a Sessions list and an Agent settings button. Agent settings SHALL hold the agent picker (OpenCode, Claude Code, Cerbo's built-in agent Agilo, Codex and Antigravity) together with the other settings of the agent, the permission control among them. Picking another agent SHALL start a new session with it, unless that agent is not set up or signed in, in which case the tab SHALL show how to do that.

#### Scenario: Switch agent
- **WHEN** the user opens Agent settings and picks Claude Agent
- **THEN** a new session SHALL start with Claude Agent

#### Scenario: Pick Codex or Antigravity
- **WHEN** Codex or Antigravity is available and the user picks it
- **THEN** the chosen agent is remembered and a new session starts with it, or the sign-in hint is shown when it is not signed in

#### Scenario: Send context alone### Requirement: Composer

The composer SHALL send on Enter and add a new line on Shift+Enter. A new message SHALL start with no context: the open page SHALL NOT be added on its own. The composer SHALL show the context the person added as removable chips: pages and objects as a chip with their title, passages as a quote chip with the start of the passage and its source. Typing `@` SHALL offer vault pages; choosing one SHALL put the page into the message text, in place of the typed `@query`, as a pill with its title that is removed as a whole. The message SHALL be sent with each pill as the Markdown link `[Title](cerbo:///<uuid>)` in its text and SHALL NOT add the page as context. A sent or waiting message SHALL show each `cerbo:///` link of its text as a pill with the title that opens the object. Pasted content SHALL be inserted as plain text. The message SHALL be sendable when it has some text or at least one context chip; with an empty field the context chips SHALL be the whole message, and the agent SHALL get no empty text block; pasted files SHALL become attachments. While the agent works or is still starting, a message that is sent SHALL wait in a queue and go out when the agent is free, and the person SHALL be able to take a waiting message out of the queue. While the agent works, a cancel action SHALL be shown beside send; cancelling SHALL put the waiting messages back into the composer.

#### Scenario: No context by default
- **WHEN** a page is open and the person types a message and sends it without adding context
- **THEN** the message SHALL be sent with no context

#### Scenario: Mention a page
- **WHEN** the user types `compare @ven` and chooses "Vendor onboarding"
- **THEN** the field SHALL show "compare " followed by a "Vendor onboarding" pill, and no context chip SHALL be added

#### Scenario: Send a mention
- **WHEN** the user sends "compare " followed by the "Vendor onboarding" pill and " with last year"
- **THEN** the agent SHALL get the text `compare [Vendor onboarding](cerbo:///<uuid>) with last year` and no context entry for the page
- **AND** the sent message SHALL show "compare ", a "Vendor onboarding" pill and " with last year"

#### Scenario: Open a mentioned page
- **WHEN** the user clicks the pill in a sent message
- **THEN** the page SHALL open

#### Scenario: Remove a pill
- **WHEN** the caret is right after a pill and the user presses Backspace
- **THEN** the whole pill SHALL be removed

#### Scenario: Send while the agent works
- **WHEN** the agent is working and the user sends a message
- **THEN** the message SHALL be listed as waiting and SHALL be sent when the turn ends

#### Scenario: Window fell behind
- **WHEN** the daemon tells the window it dropped events for it (`resync`)
- **THEN** the panel SHALL read the sessions, the open feed and the pending approvals again, so nothing stays missing

#### Scenario: Remove a context chip
- **WHEN** the user removes a chip and sends
- **THEN** the message SHALL be sent without that entry as context

#### Scenario: Paste text
- **WHEN** the user pastes formatted text
- **THEN** it SHALL be inserted as plain text and no attachment SHALL be added


- **WHEN** the composer holds a quote chip with a comment and its field is empty
- **THEN** the send action SHALL be enabled
- **AND** sending SHALL send the quote chip as the whole message, with no text block

#### Scenario: Nothing to send
- **WHEN** the field holds only spaces and there is no context chip
- **THEN** the send action SHALL be disabled

### Requirement: Approval cards

In `approve` mode, each pending change SHALL appear in the feed as a card showing the page and the difference, with Approve and Reject actions. Answering SHALL update the card to show the outcome. A card for a request that timed out SHALL show that.

#### Scenario: Approve an edit
- **WHEN** the user presses Approve on an edit card
- **THEN** the edit SHALL apply, the card SHALL show Applied, and the agent SHALL continue

#### Scenario: Pending while the panel was closed
- **WHEN** a request arrived while the panel was hidden
- **THEN** the Agent tab icon SHALL show a waiting mark and the card SHALL be there when the tab opens

### Requirement: Permission control

Agent settings SHALL show the vault's agent permission and let the user switch between read-only, auto and approve. Switching to a wider permission (read-only to auto or approve, approve to auto) SHALL ask for confirmation.

#### Scenario: Widen asks
- **WHEN** the user switches from approve to auto
- **THEN** a confirmation SHALL explain that edits will apply without asking

### Requirement: Changed pages are visible

When the agent changes an object, the feed SHALL link to it, once per object and turn, and opening it SHALL show the new content. If the object is open and clean it SHALL refresh by itself.

When the turn's `page_changed` events for that object carry files, clicking the link SHALL open the object in the main area as a read-only word diff, per file, from the `before` of the turn's first event that carried the file to the `after` of its last: removed text struck through in red, added text in green, unchanged text as is, with a heading per file when there are several. A bar over the diff SHALL name it as the agent's changes and offer "Close diff", which SHALL show the object in its editor or viewer again. Opening any object SHALL close the diff. When the events carry no files, clicking the link SHALL open the object as before.

#### Scenario: Open the changed page
- **WHEN** the user clicks the page link in an applied-change row whose events carry no files
- **THEN** the page SHALL open with the agent's edit

#### Scenario: See what the agent changed
- **WHEN** the agent changed "a b c" to "a x c" in a turn and the user clicks its row
- **THEN** the main area SHALL show "b" struck through in red and "x" in green between "a" and "c"

#### Scenario: Two writes in one turn show as one diff
- **WHEN** the agent changed "a" to "b" and then "b" to "c" in one turn
- **THEN** the row's diff SHALL show "a" removed and "c" added, and no "b"

#### Scenario: See what the agent changed in a database
- **WHEN** the agent added the row "ship" to the table "Tasks" in a turn and the user clicks its row
- **THEN** the main area SHALL show a "Tasks" section with "ship" in green

#### Scenario: Close the diff
- **WHEN** the user clicks "Close diff"
- **THEN** the object SHALL show in its editor or viewer again

#### Scenario: The diff on a phone
- **WHEN** the user opens a row's diff on a phone-sized window
- **THEN** "Close diff" SHALL be on screen and the diff SHALL scroll to its end

### Requirement: Vault objects in replies are links

The agent SHALL be told, in its MCP server instructions and its `usage` guide, the vault's id and to write every page, attachment, view or vocabulary it names in a reply as a `[title](cerbo://<vault>/<uuid>)` link with a UUID taken from a tool result, so that the link opens from any application where `cerbo:` links reach Cerbo. Page text SHALL keep the `cerbo:///<uuid>` form. When the daemon does not report the vault id, the instructions SHALL ask for `[title](cerbo:///<uuid>)`. Clicking a `cerbo:` link in a reply SHALL open the object as a page link does: a page in the editor, an attachment in its default application, a view in the sidebar, the vocabulary of a `…#Term` link. A link to an object of another registered vault SHALL switch to that vault first.

#### Scenario: Instructions name the vault
- **WHEN** an agent connects to the MCP server of vault `W`
- **THEN** the server instructions SHALL contain `W` and the link form `cerbo://W/<uuid>`

#### Scenario: Open a page from a reply
- **WHEN** the user clicks `[Trip](cerbo:///P)` or `[Trip](cerbo://W/P)` in a reply and `P` is a page of the open vault `W`
- **THEN** page `P` SHALL open in the editor

#### Scenario: Open an attachment from a reply
- **WHEN** the user clicks a link to an attachment of the open vault
- **THEN** the file SHALL open in its default application

#### Scenario: Object of another vault
- **WHEN** the user clicks `cerbo://W/P` and `W` is another registered vault
- **THEN** Cerbo SHALL switch to `W` and open `P`

### Requirement: Empty and error states

With no agent available the tab SHALL explain how to install one and which commands Cerbo looks for, including `codex-acp` and `agy`. With the chosen agent not signed in the tab SHALL say how to sign in; for Agilo it SHALL show the form for its settings instead. With the daemon unreachable it SHALL show the daemon-unavailable message with Retry.

#### Scenario: No agent installed
- **WHEN** no agent is found
- **THEN** the tab SHALL explain what to install and offer a recheck action

#### Scenario: Agilo not set up
- **WHEN** Agilo is chosen and has no settings yet
- **THEN** the tab SHALL show the form for its base URL, model and API key

### Requirement: Add a selection to the chat context

When text is selected in a note (the editor or its preview) or in the agent chat, right-clicking the selection SHALL open a menu with **Add selection to chat context** and **Comment…**; in a note it SHALL also offer **Add page to chat context**. Choosing Add selection SHALL add the selected text as a quote chip whose source is the note's page, or the chat. Adding context SHALL show the Agent tab of the right panel and focus the composer. Adding the same passage from the same source twice SHALL add one chip.

#### Scenario: Quote a passage of a note
- **WHEN** the person selects "net 30 days" in the page "Vendor onboarding", right-clicks it and chooses Add selection to chat context
- **THEN** the composer SHALL show a quote chip with "net 30 days" from "Vendor onboarding", and the Agent tab SHALL be shown

#### Scenario: Quote the agent's answer
- **WHEN** the person selects a sentence of the agent's answer and chooses Add selection to chat context
- **THEN** the composer SHALL show a quote chip of that sentence from the chat

#### Scenario: Phone
- **WHEN** the window is phone-sized and the person adds a selection
- **THEN** the Agent panel SHALL open with the quote chip and the send button on screen

### Requirement: Add the open page from its text

Right-clicking the text of an open note (its editor or preview) SHALL open a menu with **Add page to chat context**, with or without a selection. Choosing it SHALL add the note as an object chip. Without a selection, right-clicking the agent chat SHALL leave the native menu.

#### Scenario: Add the page from its text
- **WHEN** the person right-clicks the text of "Vendor onboarding" with nothing selected and chooses Add page to chat context
- **THEN** the composer SHALL show a chip "Vendor onboarding" and sending SHALL carry the page as context

### Requirement: Comment on a selection

While text is selected in a note or in the agent chat, a **Comment** bubble SHALL appear above the selection. Choosing it (or **Comment…** in the right-click menu) SHALL open a dialog showing the selected passage and a field for the person's comment. Adding the comment SHALL put the passage, its source and the comment into the chat context as one quote chip that shows the comment; an empty comment SHALL not be added. Cancelling SHALL add nothing. The bubble SHALL go away when the selection is cleared.

#### Scenario: Comment on a passage of a note
- **WHEN** the person selects "net 30 days" in "Vendor onboarding", chooses Comment, types "too long" and adds it
- **THEN** the composer SHALL show a quote chip with "net 30 days", its source and "too long", and the sent message SHALL carry the quote, the page's IRI and the comment

#### Scenario: Cancel a comment
- **WHEN** the person opens the comment dialog and cancels it
- **THEN** no chip SHALL be added

#### Scenario: Phone
- **WHEN** the window is phone-sized and the dialog is taller than the screen
- **THEN** its Add button SHALL still be reachable

### Requirement: Add an object to the chat context

The tree's row menu of a page or any other object SHALL offer **Add to chat context**, in All notes and in views. Choosing it SHALL add the object as a chip, show the Agent tab and focus the composer. An object already in the context SHALL not be added twice.

#### Scenario: Add a page from the tree
- **WHEN** the person right-clicks "Vendor onboarding" in the tree and chooses Add to chat context
- **THEN** the composer SHALL show a chip "Vendor onboarding" and sending SHALL carry it as context

#### Scenario: Add a database
- **WHEN** the person adds the database "Contacts" from the tree
- **THEN** the message SHALL carry the database as context

### Requirement: Paste from the system clipboard

When a paste into the composer carries no file, and its text is empty or only the path list a file manager leaves beside copied files, the composer SHALL ask the system clipboard for copied files and, without any, for a picture, and SHALL attach what it gets within the limits of a message. A picture taken this way SHALL be named `pasted-image.png`. With nothing on the clipboard the text SHALL be pasted as plain text.

#### Scenario: A picture the webview did not expose
- **WHEN** a picture is on the system clipboard and the paste event carries no file and no text
- **THEN** the composer SHALL show the chip `pasted-image.png` with a thumbnail

#### Scenario: A picture the webview exposes
- **WHEN** a picture is on the system clipboard and the person presses Ctrl+V in the composer
- **THEN** the composer SHALL show one chip for the picture

#### Scenario: Files copied in a file manager
- **WHEN** the person copied `report.pdf` in a file manager and pastes into the composer
- **THEN** the composer SHALL show the chip `report.pdf` and SHALL NOT insert the file's path as text

#### Scenario: Plain text
- **WHEN** the clipboard holds only the text `hello`
- **THEN** `hello` SHALL be inserted as plain text and no chip SHALL appear

### Requirement: Attach files to a message

The composer SHALL take files as attachments of the message being written, three ways: pasting them, dropping them on the agent panel, and choosing them with an attach button that opens the system's file chooser. Each attachment SHALL be a removable chip above the field with the file's name and size, and a picture SHALL show a thumbnail. A message SHALL be sendable with attachments and no text. At most 10 files of at most 10 MiB each and 20 MiB together SHALL be attached to one message; a file over a limit SHALL NOT be attached and the composer SHALL say why. A message that waits for the agent SHALL keep its attachments, and cancelling the turn SHALL bring them back into the composer with its text. A sent message SHALL show its attachments as chips with their names. On a phone-sized window the attach button and the chips SHALL be on screen.

#### Scenario: Paste a picture
- **WHEN** the user pastes a picture from the clipboard
- **THEN** a chip with its name and a thumbnail SHALL appear above the field and the field's text SHALL NOT change

#### Scenario: Drop a file
- **WHEN** the user drops a file from another application on the agent panel
- **THEN** it SHALL be attached

#### Scenario: Choose a file on a phone
- **WHEN** the user taps the attach button and chooses a file
- **THEN** it SHALL be attached

#### Scenario: Send only an attachment
- **WHEN** a picture is attached, the field is empty and the user sends
- **THEN** the message SHALL be sent and SHALL show a chip with the picture's name, and the composer SHALL have no attachments left

#### Scenario: Remove an attachment
- **WHEN** the user removes an attachment chip and sends
- **THEN** the message SHALL be sent without that file

#### Scenario: Too large
- **WHEN** the user attaches a file of 11 MiB
- **THEN** it SHALL NOT be attached and the composer SHALL say that a file may be at most 10 MiB

#### Scenario: Cancel brings attachments back
- **WHEN** a message with an attachment waits for the agent and the user cancels the turn
- **THEN** the attachment SHALL be in the composer again

### Requirement: A compact comment box

The comment dialog SHALL be one compact card: the source and the quoted
passage, then a text input with a small send button. It SHALL NOT reserve
more vertical space than its content needs.

#### Scenario: A short comment

- **WHEN** the person selects a passage and opens the comment dialog
- **THEN** the source, the passage and a one-line input with a small send button are shown together
- **AND** the dialog is no taller than that content

#### Scenario: A long passage

- **WHEN** the quoted passage is longer than the preview
- **THEN** the passage scrolls in its own box and the input and send button stay on screen

### Requirement: Enter sends the comment

Pressing Enter in the comment input SHALL add the quote with the comment to
the agent chat context and close the dialog. Shift+Enter SHALL add a line to
the comment instead. The send button SHALL be disabled while the comment is
empty.

#### Scenario: Enter sends

- **WHEN** the person types a comment and presses Enter
- **THEN** the quote and comment are added to the chat context and the dialog closes

#### Scenario: Shift+Enter

- **WHEN** the person presses Shift+Enter
- **THEN** the input gets a new line and nothing is sent

#### Scenario: An empty comment

- **WHEN** the input is empty
- **THEN** the send button is disabled

#### Scenario: On a phone

- **WHEN** the dialog is shown in a phone-sized window
- **THEN** the input and the send button are on screen

### Requirement: New session shows immediately

When the person starts a new session (the header's New session button or by
picking another agent), the Agent tab SHALL immediately leave the previous
conversation and show an empty new chat with a spinner and a label saying that
the chosen agent is initializing. This SHALL appear before the daemon answers
the create request and SHALL remain while the session is in the `starting`
state. Sending SHALL be disabled until the session exists; after it exists and
is starting, messages SHALL queue as before. If creating the session fails, the
previous conversation SHALL return and the error SHALL be shown.

#### Scenario: Click New session while creation is slow
- **WHEN** the person clicks New session and the daemon takes several seconds to answer
- **THEN** the old feed disappears at once and the panel shows a spinner with "Initializing OpenCode…"

#### Scenario: Agent still starting
- **WHEN** the create request has answered but the agent has not become ready
- **THEN** the spinner and initializing label remain until the session is idle

#### Scenario: Creation fails
- **WHEN** the create request is refused
- **THEN** the previous conversation is shown again and the error appears
