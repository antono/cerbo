# Spec Delta

## ADDED Requirements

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
