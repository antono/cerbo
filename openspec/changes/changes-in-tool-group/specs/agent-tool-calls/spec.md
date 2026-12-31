## MODIFIED Requirements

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

## ADDED Requirements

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
