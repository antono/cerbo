# agent-tool-calls Specification

## Purpose

TBD - created by archiving change group-tool-calls. Update Purpose after archive.

## Requirements

### Requirement: Tool calls in a row are one line

Tool calls that follow each other in the agent's feed, with no message,
thought, approval or notice between them, SHALL be drawn as one group, closed
by default, as a single line. While any call of the group runs, the line SHALL
show an animated brain spinner and the name of the running call; once all are
done it SHALL show a check (a cross when any failed), the number of calls and
the number that failed. A person who prefers reduced motion SHALL get the
spinner without motion.

#### Scenario: A turn with several calls

- **WHEN** the agent makes 7 tool calls in a row and 1 of them fails
- **THEN** the feed shows one closed line reading "7 tool calls · 1 failed" with a cross

#### Scenario: A call running

- **WHEN** the third call of a group is running
- **THEN** the line shows the brain spinner and the third call's name

### Requirement: The group opens to a dense list

A tap on the group's line SHALL open the list of its calls, one line each,
stacked without gaps; a second tap SHALL close it. A group opened by the
person SHALL stay open while new calls join it.

#### Scenario: Opening a group

- **WHEN** the person taps a group's line
- **THEN** every call of the group shows as one line, in order

### Requirement: One call open at a time

Each call in an open group SHALL open to its details (the tool's own name,
the call id, input and output with Copy buttons). Opening a call SHALL close
any other open call of the same group.

#### Scenario: Accordion

- **WHEN** the first call is open and the person opens the second
- **THEN** the second shows its details and the first is closed

### Requirement: A finished call stays finished
A call reported completed or failed SHALL keep that status when the agent later reports it pending or in progress, so its group never spins after the work is done.

#### Scenario: An agent reports a done call running again
- **WHEN** a call was reported completed and a later update says it is in progress
- **THEN** the call stays completed and its group shows no spinner

### Requirement: An opened group is shown in full
An opened group SHALL be as tall as its calls, however long the conversation around it; the feed scrolls instead of squeezing it.

#### Scenario: A long answer after the calls
- **WHEN** the conversation is taller than the panel and a group is opened
- **THEN** every call of the group can be seen and opened
