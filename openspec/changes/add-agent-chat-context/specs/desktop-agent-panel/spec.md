# Spec Delta

## MODIFIED Requirements

### Requirement: Composer

The composer SHALL send on Enter and add a new line on Shift+Enter. A new message SHALL start with no context: the open page SHALL NOT be added on its own. The composer SHALL show the context the person added as removable chips: pages and objects as a chip with their title, passages as a quote chip with the start of the passage and its source. Typing `@` SHALL offer vault pages to add as context. While the agent works, the send action SHALL become a cancel action. While the agent is still starting, the send action SHALL be disabled.

#### Scenario: No context by default
- **WHEN** a page is open and the person types a message and sends it without adding context
- **THEN** the message SHALL be sent with no context

#### Scenario: Mention a page
- **WHEN** the user types `@ven` and chooses "Vendor onboarding"
- **THEN** the page SHALL be added to the message as context

#### Scenario: Window fell behind
- **WHEN** the daemon tells the window it dropped events for it (`resync`)
- **THEN** the panel SHALL read the sessions, the open feed and the pending approvals again, so nothing stays missing

#### Scenario: Remove a context chip
- **WHEN** the user removes a chip and sends
- **THEN** the message SHALL be sent without that entry as context

## ADDED Requirements

### Requirement: Add a selection to the chat context

When text is selected in a note (the editor or its preview) or in the agent chat, right-clicking the selection SHALL open a menu with **Add to chat context**. Choosing it SHALL add the selected text as a quote chip whose source is the note's page, or the chat. Without a selection the native menu SHALL be shown. Adding context SHALL show the Agent tab of the right panel and focus the composer. Adding the same passage from the same source twice SHALL add one chip.

#### Scenario: Quote a passage of a note
- **WHEN** the person selects "net 30 days" in the page "Vendor onboarding", right-clicks it and chooses Add to chat context
- **THEN** the composer SHALL show a quote chip with "net 30 days" from "Vendor onboarding", and the Agent tab SHALL be shown

#### Scenario: Quote the agent's answer
- **WHEN** the person selects a sentence of the agent's answer and chooses Add to chat context
- **THEN** the composer SHALL show a quote chip of that sentence from the chat

#### Scenario: Phone
- **WHEN** the window is phone-sized and the person adds a selection
- **THEN** the Agent panel SHALL open with the quote chip and the send button on screen

### Requirement: Add an object to the chat context

The tree's row menu of a page or any other object SHALL offer **Add to chat context**, in All notes and in views. Choosing it SHALL add the object as a chip, show the Agent tab and focus the composer. An object already in the context SHALL not be added twice.

#### Scenario: Add a page from the tree
- **WHEN** the person right-clicks "Vendor onboarding" in the tree and chooses Add to chat context
- **THEN** the composer SHALL show a chip "Vendor onboarding" and sending SHALL carry it as context

#### Scenario: Add a database
- **WHEN** the person adds the database "Contacts" from the tree
- **THEN** the message SHALL carry the database as context
