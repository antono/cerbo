# agent-context-pill Specification

## Purpose

Show how much of the active session's context window is in use and what fills
it, from what the agent reports.

## Requirements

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

#### Scenario: An agent that reports only the total

- **WHEN** the agent reports the used tokens and the window's size but no parts
- **THEN** the summary shows the use and the free room and says the agent tells only the total

#### Scenario: On a phone

- **WHEN** the summary is opened on a phone-sized window
- **THEN** it is on screen whole

### Requirement: Context window summary look

The summary SHALL draw the window as a ring gauge of its use and a
proportional bar of its parts, each part in its own colour in a stable hue
for its label, with the room left after them. It SHALL show the spent tokens
and the cost as compact stat tiles, and list the parts with a coloured dot,
a share bar, their tokens and their share.

#### Scenario: Agilo's parts in the ledger

- **WHEN** Agilo answers with its estimated parts
- **THEN** the bar and ledger list Tools, Conversation and System prompt, biggest first,
  in distinct colours, with the room left in the window after them
