## MODIFIED Requirements

### Requirement: Composer

The composer SHALL send on Enter and add a new line on Shift+Enter. A new message SHALL start with no context: the open page SHALL NOT be added on its own. The composer SHALL show the context the person added as removable chips: pages and objects as a chip with their title, passages as a quote chip with the start of the passage and its source. Typing `@` SHALL offer vault pages; choosing one SHALL put the page into the message text, in place of the typed `@query`, as a pill with its title that is removed as a whole. The message SHALL be sent with each pill as the Markdown link `[Title](cerbo:///<uuid>)` in its text and SHALL NOT add the page as context. A sent or waiting message SHALL show each `cerbo:///` link of its text as a pill with the title that opens the object. Pasted text SHALL be inserted as plain text; pasted files SHALL become attachments. While the agent works, the send action SHALL become a cancel action. While the agent is still starting, the send action SHALL be disabled.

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

#### Scenario: Window fell behind
- **WHEN** the daemon tells the window it dropped events for it (`resync`)
- **THEN** the panel SHALL read the sessions, the open feed and the pending approvals again, so nothing stays missing

#### Scenario: Remove a context chip
- **WHEN** the user removes a chip and sends
- **THEN** the message SHALL be sent without that entry as context

#### Scenario: Paste text
- **WHEN** the user pastes formatted text
- **THEN** it SHALL be inserted as plain text and no attachment SHALL be added

## ADDED Requirements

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
