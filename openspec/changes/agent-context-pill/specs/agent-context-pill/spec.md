## ADDED Requirements

### Requirement: Context use pill

The agent panel SHALL show, for the active session, a pill with the share of
the context window in use once the agent has reported usage: the percentage
when the window's size is known, else the tokens in use. It SHALL be marked
as filling at 70% and as nearly full at 90%. Before any report it SHALL NOT
be shown.

#### Scenario: A report with a size

- **WHEN** the agent reports 74000 tokens used of 200000
- **THEN** the pill reads "37%"

#### Scenario: Nearly full

- **WHEN** the agent reports 185000 of 200000
- **THEN** the pill reads "93%" and is marked nearly full

### Requirement: Usage summary

A tap on the pill SHALL open a summary with the tokens used and the window's
size, the tokens spent in the session and the cost when reported, and each
part the agent reported with its tokens, marked as estimates when the agent
says so. It SHALL say when the agent reports no parts.

#### Scenario: Agilo's parts

- **WHEN** Agilo answered in a session
- **THEN** the summary lists "System prompt", "Tools" and "Conversation" with their estimated tokens, and the tokens spent

#### Scenario: On a phone

- **WHEN** the summary is opened on a phone-sized window
- **THEN** it is on screen whole
