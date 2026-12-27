## ADDED Requirements

### Requirement: The agent knows the shared host paths

On the first message of a live session with host access on, the prompt SHALL
include a hidden text note before the person's text naming every shared path
and its mode (`read only` or `read and write`). With no shared paths it SHALL
say that every path asks the person first. The note SHALL NOT be part of the
message event.

#### Scenario: First message with host access on

- **WHEN** the vault has host access on with `/data/in` read-only and `/data/out` read-and-write, and the person sends the first message of a session
- **THEN** the agent SHALL receive a note naming both paths and their modes before the text

#### Scenario: On without paths

- **WHEN** host access is on with no allowed path and the person sends the first message
- **THEN** the note SHALL say that every path asks the person first

#### Scenario: Hidden from the feed

- **WHEN** a message was sent with a host access note
- **THEN** the feed SHALL show only the person's text and context

### Requirement: Host access changes are told with the next message

When the vault's host access differs from what the live session was last told
(turned on or off, a path added or removed, or a mode changed), the next
message SHALL carry a hidden note before the person's text with the new list.
Turning it off after it was on SHALL say files outside the vault are not
shared. No note SHALL be added when nothing changed or while host access is
off and was never on. The note SHALL reach every agent, Agilo included.

#### Scenario: Path added or its mode changed

- **WHEN** the person adds `/data/reports` read-only or changes `/data/in` to read-and-write during a session and sends a message
- **THEN** the agent SHALL receive a note with the new list before the text

#### Scenario: Access removed

- **WHEN** host access was on and the person removes the last path or turns host access off, then sends a message
- **THEN** the agent SHALL receive a note saying the path is no longer shared or host access is off

#### Scenario: Nothing changed

- **WHEN** the person sends another message without changing host access
- **THEN** the agent SHALL receive no host access note

#### Scenario: Off from the start

- **WHEN** host access is off and has never been on in a live session and the person sends the first message
- **THEN** the agent SHALL receive no host access note

#### Scenario: Every agent including Agilo

- **WHEN** any agent, Agilo included, runs a session where host access is on or changes
- **THEN** the note SHALL reach it in the prompt before the person's text
