# agent-tool-calls Specification

## Purpose

How the agent chat shows the agent's work between its messages: tool calls,
thoughts and changed objects folded into one line that opens to its steps.

## Requirements

### Requirement: Tool calls in a row are one line

Tool calls, thoughts and changed objects that follow each other in the feed
SHALL be one group, closed by default, as a single line; any other item ends
it. While a call runs, the line SHALL show an animated brain spinner (still
under reduced motion) and the running call's name; once all are done, a check
(a cross when any failed), the number of calls and the number that failed.

#### Scenario: A turn with several calls

- **WHEN** the agent makes 7 tool calls in a row and 1 of them fails
- **THEN** the feed shows one closed line reading "7 tool calls · 1 failed" with a cross

#### Scenario: A call running

- **WHEN** the third call of a group is running
- **THEN** the line shows the brain spinner and the third call's name

### Requirement: The group opens to a dense list

A tap on the group's line SHALL open the list of its steps (calls, thoughts
and changed objects), one line each, in order, stacked without gaps; a second
tap SHALL close it. A thought's line SHALL show "Thinking" and the thought's
first line. A changed object's line SHALL show "Changed" and the object's
title. A group opened by the person SHALL stay open while new steps join it.

#### Scenario: Opening a group

- **WHEN** the person taps a group's line
- **THEN** every call, thought and changed object of the group shows as one line, in order

### Requirement: One call open at a time

Each call in an open group SHALL open to its details (the tool's own name,
the call id, input and output with Copy buttons), and each thought to its
text. Opening a step SHALL close any other open step of the same group. A
group of one thought alone SHALL open with the thought's text shown.

#### Scenario: Accordion

- **WHEN** the first call is open and the person opens the second
- **THEN** the second shows its details and the first is closed

#### Scenario: Opening a thought

- **WHEN** a call is open and the person opens a thought of the same group
- **THEN** the thought's text shows and the call is closed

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

### Requirement: Thoughts do not count as calls

A group's line SHALL count its tool calls only. While no call runs and the
agent is thinking, the line SHALL show the spinner and "Thinking". A group of
thoughts alone SHALL read "Thinking", without a check.

#### Scenario: Thinking between calls

- **WHEN** the agent thinks, makes a call, thinks again and makes two more calls
- **THEN** the feed shows one closed line reading "3 tool calls"

#### Scenario: Thinking now

- **WHEN** a turn runs, the group's calls are done and its newest step is a thought
- **THEN** the line shows the brain spinner and "Thinking" with the number of calls

#### Scenario: Only a thought

- **WHEN** the agent thinks and then answers, with no call
- **THEN** the thought is one closed line reading "Thinking"

### Requirement: Changed objects are steps

A finished group's line SHALL say how many objects changed, apart from its
calls. A tap on a changed object's row SHALL open the agent's changes, or the
object when no texts are known. A changed object with no other step next to it
SHALL be one row of its own, without a group to open first.

#### Scenario: A change between calls

- **WHEN** the agent makes a call, changes a note and makes another call
- **THEN** the feed shows one closed line reading "2 tool calls · 1 changed"

#### Scenario: Opening the change

- **WHEN** the person opens that group and taps the changed note's row
- **THEN** the main area shows what the agent changed

#### Scenario: Only a change

- **WHEN** a changed object stands between two messages
- **THEN** one row reads "Changed" with its title, and one tap opens the change
