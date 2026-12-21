## MODIFIED Requirements

### Requirement: Composer

The composer SHALL send on Enter and add a new line on Shift+Enter. A new message SHALL start with no context: the open page SHALL NOT be added on its own. The composer SHALL show the context the person added as removable chips: pages and objects as a chip with their title, passages as a quote chip with the start of the passage and its source. Typing `@` SHALL offer vault pages; choosing one SHALL put the page into the message text, in place of the typed `@query`, as a pill with its title that is removed as a whole. The message SHALL be sent with each pill as the Markdown link `[Title](cerbo:///<uuid>)` in its text and SHALL NOT add the page as context. A sent or waiting message SHALL show each `cerbo:///` link of its text as a pill with the title that opens the object. Pasted content SHALL be inserted as plain text. The message SHALL be sendable when it has some text or at least one context chip; with an empty field the context chips SHALL be the whole message, and the agent SHALL get no empty text block. While the agent works, the send action SHALL become a cancel action. While the agent is still starting, the send action SHALL be disabled.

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

#### Scenario: Send context alone
- **WHEN** the composer holds a quote chip with a comment and its field is empty
- **THEN** the send action SHALL be enabled
- **AND** sending SHALL send the quote chip as the whole message, with no text block

#### Scenario: Nothing to send
- **WHEN** the field holds only spaces and there is no context chip
- **THEN** the send action SHALL be disabled
